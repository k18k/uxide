//! `uxide clean`: makes space on the disk, and how much there is.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::project::Project;
use crate::util::{output, remove_folder};
use crate::{android, ios, patch, web};

/// With less than this a build can fail in the middle.
const LITTLE: u64 = 10_000_000_000;

/// A size as people read it.
pub fn readable(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1e9 { format!("{:.1} GB", bytes / 1e9) } else { format!("{:.1} MB", bytes / 1e6) }
}

/// What a file or a folder takes on the disk. Cargo gives many files two names: they count once.
pub fn size(path: &Path) -> u64 {
    fn add(path: &Path, seen: &mut HashSet<(u64, u64)>) -> u64 {
        let Ok(about) = path.symlink_metadata() else { return 0 };
        if about.is_dir() {
            let inside = std::fs::read_dir(path).into_iter().flatten().flatten();
            return inside.map(|entry| add(&entry.path(), seen)).sum();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if about.nlink() > 1 && !seen.insert((about.dev(), about.ino())) {
                return 0;
            }
        }
        #[cfg(not(unix))]
        let _ = &seen;
        about.len()
    }
    add(path, &mut HashSet::new())
}

/// How much is free on the disk of this folder, where a command says it.
pub fn free(folder: &Path) -> Option<u64> {
    if cfg!(windows) {
        return None;
    }
    let table = output(Command::new("df").arg("-Pk").arg(folder)).ok()?;
    read_free(&table)
}

fn read_free(table: &str) -> Option<u64> {
    let blocks: u64 = table.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(blocks * 1024)
}

/// Says it before a build when the disk is nearly full.
pub fn warn() {
    let Some(free) = std::env::current_dir().ok().and_then(|folder| free(&folder)) else { return };
    if free < LITTLE {
        println!("Only {} are free on this disk. `uxide clean` deletes old builds of this app.", readable(free));
    }
}

/// What can be built again. The names for crash reports cannot, so they are never in it.
fn parts(project: &Project, all: bool) -> Vec<PathBuf> {
    let target = &project.target_dir;
    let entries = |folder: &Path| {
        let inside = std::fs::read_dir(folder).into_iter().flatten().flatten();
        inside.map(|entry| entry.path()).filter(|path| path.is_dir()).collect::<Vec<_>>()
    };
    let mut parts = vec![target.join("uxide/hot-build")];
    // The generated projects of every app and variant, with what Xcode and Gradle have built.
    let projects = entries(&target.join("uxide")).into_iter().filter(|path| !path.ends_with("hot-build"));
    parts.extend(projects.flat_map(|project| entries(&project)).filter(|path| !path.ends_with("symbols")));
    let triples = android::TARGETS.iter().chain(&ios::TARGETS).chain(&[web::TARGET, patch::TARGET]);
    let triples: Vec<_> = triples.map(|triple| target.join(triple)).collect();
    if all {
        parts.extend(triples);
        parts.extend(["debug", "release"].map(|name| target.join(name)));
    } else {
        parts.extend(triples.iter().map(|triple| triple.join("release")));
        parts.push(target.join("release"));
    }
    parts.retain(|part| part.is_dir());
    parts
}

pub fn run(all: bool) -> Result<(), String> {
    let project = Project::find()?;
    let mut freed = 0;
    for part in parts(&project, all) {
        let size = size(&part);
        remove_folder(&part)?;
        println!("{:>9}  {}", readable(size), crate::util::relative(&part, &project.workspace_root));
        freed += size;
    }
    println!("Deleted {} of builds.", readable(freed));
    let left = size(&project.target_dir);
    if !all && left > 0 {
        println!(
            "{} are left, for the next `uxide run` to be quick. `uxide clean --all` deletes them too.",
            readable(left)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_free_space_is_read_from_what_df_prints() {
        let table = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 971350180 723517440 219152384 77% /data\n";
        assert_eq!(read_free(table), Some(219_152_384 * 1024));
        assert_eq!(read_free("nothing"), None);
    }

    #[test]
    fn sizes_are_readable() {
        assert_eq!(readable(118_000_000_000), "118.0 GB");
        assert_eq!(readable(55_698_919), "55.7 MB");
    }

    #[cfg(unix)]
    #[test]
    fn a_file_with_two_names_counts_once() {
        let folder = std::env::temp_dir().join(format!("uxide-size-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("inner")).unwrap();
        std::fs::write(folder.join("a"), [0; 1000]).unwrap();
        std::fs::hard_link(folder.join("a"), folder.join("inner/b")).unwrap();
        assert_eq!(size(&folder), 1000);
        remove_folder(&folder).unwrap();
    }
}
