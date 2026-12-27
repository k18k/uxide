use serde::Deserialize;
use uxpdf::prelude::*;

#[derive(Deserialize)]
struct Input {
    name: String,
    title: String,
    contact: Vec<String>,
    website: String,
    about: String,
    jobs: Vec<Job>,
    skills: Vec<String>,
    languages: Vec<String>,
}

#[derive(Deserialize)]
struct Job {
    role: String,
    company: String,
    years: String,
    points: Vec<String>,
}

#[component]
fn Section(title: &str, children: Children) {
    uxpdf! {
        View { padding_top: 18, gap: 6,
            Heading { level: 3, color: Color::ACCENT, padding: 0, "{title}" }
            { children }
        }
    }
}

#[pdf(name = resume, theme = Theme::new(Color::hex(0x2B8A3E)).font_size(9.5), title = format!("{}, {}", input.name, input.title), language = "en", margin = 44)]
fn Resume(input: Json<Input>) {
    uxpdf! {
        Text { font_size: 28, bold: true, line_height: 1.2, "{input.name}" }
        Text { font_size: 13, color: Color::MUTED, "{input.title}" }
        Row { gap: 28, padding_top: 6,
            View { grow: 1,
                Section { title: "About", Text { "{input.about}" } }
                Section { title: "Work",
                    for job in &input.jobs {
                        View { keep_together: true, padding_bottom: 8,
                            Row { justify: Justify::SpaceBetween, gap: 12,
                                Text { bold: true, "{job.role}" }
                                Text { color: Color::MUTED, "{job.years}" }
                            }
                            Text { color: Color::MUTED, padding_bottom: 3, "{job.company}" }
                            List { for point in &job.points { "{point}" } }
                        }
                    }
                }
            }
            View { width: 150,
                Section { title: "Contact",
                    for line in &input.contact { "{line}" }
                    Text { color: Color::ACCENT, link: format!("https://{}", input.website), "{input.website}" }
                }
                Section { title: "Skills",
                    Row { wrap: true, gap: 5,
                        for skill in &input.skills {
                            Text { padding_x: 7, padding_y: 3, corner_radius: 8, background: Color::ACCENT.tint(0.12), font_size: 8.5, "{skill}" }
                        }
                    }
                }
                Section { title: "Languages", for language in &input.languages { "{language}" } }
            }
        }
    }
}

uxpdf::generators!(Resume);
