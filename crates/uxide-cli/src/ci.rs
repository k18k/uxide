//! `uxide ci github`: a workflow that tests every push and ships every tag.

use std::path::Path;

use crate::project::Project;

const GITHUB: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates/github.yml"));
const PLACE: &str = ".github/workflows/app.yml";

/// Writes the workflow into the repository of the current project.
pub fn run(host: &str) -> Result<(), String> {
    let project = Project::find()?;
    // The key may have another name already.
    let keystore = project.config.android.signing.as_ref().map(|signing| signing.keystore.display().to_string());
    write(host, &project.workspace_root, keystore.as_deref())
}

pub fn write(host: &str, folder: &Path, keystore: Option<&str>) -> Result<(), String> {
    if host != "github" {
        return Err(format!("there is a workflow for `github` only, not for `{host}`"));
    }
    let file = folder.join(PLACE);
    if file.exists() {
        return Err(format!("there is a {PLACE} already"));
    }
    let workflow = GITHUB
        .replace("{{version}}", env!("CARGO_PKG_VERSION"))
        .replace("{{keystore}}", keystore.unwrap_or("release.jks"));
    crate::util::write_if_changed(&file, workflow.as_bytes())?;
    println!("Wrote {PLACE}: it tests every push, and a tag like v1.0.0 goes to the stores.");
    println!("The keys for that are explained at https://k18k.github.io/uxide/guide/ci.html");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::GITHUB;

    #[test]
    fn every_action_of_the_workflow_is_pinned() {
        for line in GITHUB.lines().filter(|line| line.contains("uses:")) {
            let hash = line.split('@').nth(1).and_then(|rest| rest.split(' ').next()).unwrap_or_default();
            assert!(hash.len() == 40 && line.contains(" # v"), "{line}");
        }
    }
}
