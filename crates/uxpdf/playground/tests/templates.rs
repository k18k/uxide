//! The playground makes the same files as the compiler.
#![allow(dead_code)]

macro_rules! templates {
    ($($name:ident: $function:ident;)*) => { $(
        mod $name {
            include!(concat!("../../templates/", stringify!($name), ".rs"));

            pub fn compiled(data: &str) -> uxpdf::Rendered {
                use uxpdf::FromInput;
                $function(FromInput::from_input(data.into()).unwrap()).render().unwrap()
            }
        }

        #[test]
        fn $name() {
            let data = include_str!(concat!("../../templates/", stringify!($name), ".json"));
            let code = include_str!(concat!("../../templates/", stringify!($name), ".rs"));
            let compiled = $name::compiled(data);
            assert!(compiled.warnings().is_empty(), "{:?}", compiled.warnings());
            let made = uxpdf_playground::make(code, data).unwrap_or_else(|problem| panic!("{problem:?}"));
            assert_eq!(made.name, stringify!($name).replace("ticket", "tickets").replace("certificate", "certificates"));
            assert!(made.bytes == compiled.bytes(), "the files differ");
        }
    )* };
}

templates! {
    invoice: Invoice;
    monthly_report: MonthlyReport;
    letter: Letter;
    ticket: Tickets;
    certificate: Certificates;
    resume: Resume;
}
