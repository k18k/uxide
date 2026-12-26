//! Step 1 of https://github.com/k18k/uxide/issues/117: how fast is the
//! interpreter on this phone?

mod measure;

use uxide::prelude::*;

fn all() -> Result<Vec<(String, String)>, String> {
    let native = measure::native();
    let package = measure::interpreted()?;
    let [load, again, first] = measure::start()?;
    let mut lines: Vec<_> = measure::WORK
        .iter()
        .zip(native.iter().zip(&package))
        .map(|((_, _, title), ((native, a), (package, b)))| {
            let same = if a == b { "" } else { "  DIFFERENT ANSWER" };
            (title.to_string(), format!("{native:.4} ms native, {package:.4} ms wasmi, {:.0}x{same}", package / native))
        })
        .collect();
    lines.push(("Load the package".into(), format!("{load:.2} ms")));
    lines.push(("A second instance".into(), format!("{again:.2} ms")));
    lines.push(("Load up to the first screen".into(), format!("{first:.2} ms")));
    Ok(lines)
}

#[component]
fn App() -> impl IntoView {
    let lines = signal(Vec::<(String, String)>::new());
    let state = signal("Measuring, about 15 seconds".to_string());
    let measure = move || {
        state.set("Measuring, about 15 seconds".into());
        lines.set(Vec::new());
        spawn(async move {
            match background(all).await {
                Ok(done) => {
                    for (title, result) in &done {
                        println!("MEASURED {title}: {result}");
                    }
                    lines.set(done);
                    state.set("Done".into());
                }
                Err(error) => state.set(format!("Failed: {error}")),
            }
        });
    };
    measure();
    ux! {
        Stack {
            title: "wasmi on this phone",
            ScrollView {
                padding: 16,
                gap: 12,
                Text { bold: true, "{state}" }
                for (title, result) in lines.get() {
                    View { gap: 2, Text { bold: true, "{title}" } Text { font_size: 14, "{result}" } }
                }
                Button { on_click: measure, "Measure again" }
            }
        }
    }
}

#[uxide::main]
fn main() {
    uxide::launch(App);
}
