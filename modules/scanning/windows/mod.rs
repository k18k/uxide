//! Codes before the camera, read by Windows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows_core::Interface;

use super::ScannedCode;
use crate::camera::windows::{Camera, line};
use crate::module::Reply;
use crate::windows::bindings::{
    BarcodeScanner, BarcodeScannerReport, BarcodeSymbologies, ClaimedBarcodeScanner, IBarcodeScanner, IBarcodeScanner2,
    IClaimedBarcodeScanner, IClaimedBarcodeScanner1, IClosable,
};
use crate::windows::net::{bytes_of, words_of};
use crate::windows::{dialogs, from_afar};

type Found = Result<Option<ScannedCode>, String>;

/// The names of the kinds, with the numbers that Windows has for them.
fn kinds() -> windows_core::Result<Vec<(&'static str, u32)>> {
    Ok(vec![
        ("qr", BarcodeSymbologies::Qr()?),
        ("ean13", BarcodeSymbologies::Ean13()?),
        // The same with a 0 before it.
        ("ean13", BarcodeSymbologies::Upca()?),
        ("ean8", BarcodeSymbologies::Ean8()?),
        ("upce", BarcodeSymbologies::Upce()?),
        ("code128", BarcodeSymbologies::Code128()?),
        ("code39", BarcodeSymbologies::Code39()?),
        ("code93", BarcodeSymbologies::Code93()?),
        ("itf", BarcodeSymbologies::TfInt()?),
        ("codabar", BarcodeSymbologies::Codabar()?),
        ("datamatrix", BarcodeSymbologies::DataMatrix()?),
        ("pdf417", BarcodeSymbologies::Pdf417()?),
        ("aztec", BarcodeSymbologies::Aztec()?),
    ])
}

fn read(report: &BarcodeScannerReport, kinds: &[(&'static str, u32)]) -> windows_core::Result<Option<ScannedCode>> {
    let kind = report.ScanDataType()?;
    let text = String::from_utf8_lossy(&bytes_of(&report.ScanDataLabel()?)?).into_owned();
    let Some((name, _)) = kinds.iter().find(|(_, number)| *number == kind) else { return Ok(None) };
    Ok(Some(ScannedCode { text: with_zero(name, text), kind: name.to_string() }))
}

/// The twelve digits of a UPC-A as the thirteen of an EAN.
fn with_zero(kind: &str, text: String) -> String {
    if kind == "ean13" && text.len() == 12 { format!("0{text}") } else { text }
}

/// Windows reads for one program at a time, so it is given back at the end.
struct Reader {
    scanner: BarcodeScanner,
    claimed: ClaimedBarcodeScanner,
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.claimed.cast::<IClaimedBarcodeScanner1>().and_then(|own| own.StopSoftwareTriggerAsync());
        let _ = self.claimed.cast::<IClosable>().and_then(|own| own.Close());
        let _ = self.scanner.cast::<IClosable>().and_then(|own| own.Close());
    }
}

impl Reader {
    async fn new(wanted: &[&str], found: impl Fn(ScannedCode) + 'static) -> Result<Reader, String> {
        let told = |error: windows_core::Error| words_of(&error);
        // It gives nothing, which is an error here, when there is no camera.
        let asked = BarcodeScanner::GetDefaultAsync().map_err(told)?;
        let scanner = asked.await.map_err(|_| "There is no camera that Windows can read codes with")?;
        let own: IBarcodeScanner = scanner.cast().map_err(told)?;
        let known: Vec<u32> =
            async { own.GetSupportedSymbologiesAsync()?.await }.await.map_err(told)?.into_iter().collect();
        let mut kinds = kinds().map_err(told)?;
        kinds.retain(|(name, number)| known.contains(number) && (wanted.is_empty() || wanted.contains(name)));
        if kinds.is_empty() {
            return Err(format!("Codes of the kind {} cannot be read on Windows", wanted.join(", ")));
        }
        let begun = async {
            let reader = Reader { claimed: own.ClaimScannerAsync()?.await?, scanner };
            let claimed: IClaimedBarcodeScanner = reader.claimed.cast()?;
            let numbers = kinds.iter().map(|(_, number)| *number).collect::<Vec<_>>();
            claimed.SetActiveSymbologiesAsync(&windows_collections::IIterable::from(numbers))?.await?;
            claimed.SetIsDecodeDataEnabled(true)?;
            let found = from_afar(found);
            claimed
                .DataReceived(move |_, data| {
                    let report = data.ok().and_then(|data| data.Report());
                    if let Ok(Some(code)) = report.and_then(|report| read(&report, &kinds)) {
                        found(code);
                    }
                })?
                .into_token();
            claimed.EnableAsync()?.await?;
            reader.claimed.cast::<IClaimedBarcodeScanner1>()?.StartSoftwareTriggerAsync()?.await?;
            Ok(reader)
        };
        begun.await.map_err(told)
    }

    /// The name of the camera that it reads with.
    fn camera(&self) -> Option<String> {
        self.scanner.cast::<IBarcodeScanner2>().and_then(|own| own.VideoDeviceId()).ok().filter(|name| !name.is_empty())
    }
}

pub(super) fn scan(hint: String, reply: Reply<Found>) {
    scan_only(hint, &[], reply);
}

pub(super) fn scan_only(hint: String, kinds: &'static [&'static str], reply: Reply<Found>) {
    // It ends with the first code, or with the button to leave.
    let running: Rc<RefCell<Option<(Reader, Camera)>>> = Rc::default();
    let (dialog, answer) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(Some(reply))));
    let end = {
        let (running, dialog) = (running.clone(), dialog.clone());
        Rc::new(move |found: Found| {
            let Some(reply) = answer.take() else { return };
            drop(running.take());
            dialogs::take_back(dialog.get());
            reply(found);
        })
    };
    crate::tasks::start(async move {
        let found = end.clone();
        let begun = async {
            let reader = Reader::new(kinds, move |code| found(Ok(Some(code)))).await?;
            let camera = Camera::open(Some(reader.camera().ok_or("The scanner has no picture to show")?)).await?;
            Ok::<_, String>((reader, camera))
        };
        match begun.await {
            Ok((reader, camera)) => {
                let content = camera.view((!hint.is_empty()).then(|| line(&hint)));
                running.replace(Some((reader, camera)));
                let left = end.clone();
                dialog.set(dialogs::wait(Some(content), move || left(Ok(None))));
            }
            Err(reason) => end(Err(reason)),
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_digits_of_an_american_code_are_those_of_a_european_one() {
        assert_eq!(super::with_zero("ean13", "012345678905".into()), "0012345678905");
        assert_eq!(super::with_zero("ean13", "4006381333931".into()), "4006381333931");
        assert_eq!(super::with_zero("code128", "012345678905".into()), "012345678905");
    }
}
