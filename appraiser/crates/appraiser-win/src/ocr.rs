//! The Remnant pricing spec (review edit 8) and the holdings spec: the system's text recognition
//! (`Windows.Media.Ocr`) on an image in memory. Runs on the reward scan's own thread (a
//! multithreaded apartment), never on the window or hotkey thread; nothing is written anywhere.

use appraiser_core::reward::{Image, OcrLine, OcrRead, OcrWord};
use appraiser_shell::platform::ReadError;
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

/// The largest side the engine takes (2600 when the system does not say).
pub fn max_dimension() -> u32 {
    OcrEngine::MaxImageDimension().unwrap_or(2600)
}

/// The lines read in `image` for the BCP-47 `tag` (`en-US`, `zh-Hant-TW`), and their words with
/// their boxes (the holdings spec, review edit 3: the boxes were read before and only their union
/// kept).
pub fn read(image: &Image, tag: &str) -> Result<OcrRead, ReadError> {
    let fail = |e: windows::core::Error| ReadError::Failed(e.message());
    // SAFETY: joins this thread to the multithreaded apartment; a thread already in one gets
    // S_FALSE or RPC_E_CHANGED_MODE, both harmless here (the result is not needed).
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let language = Language::CreateLanguage(&HSTRING::from(tag)).map_err(fail)?;
    if !OcrEngine::IsLanguageSupported(&language).map_err(fail)? {
        return Err(ReadError::LanguageMissing(tag.to_string()));
    }
    let engine = OcrEngine::TryCreateFromLanguage(&language)
        .map_err(|_| ReadError::LanguageMissing(tag.to_string()))?;
    let writer = DataWriter::new().map_err(fail)?;
    writer.WriteBytes(&image.bgra).map_err(fail)?;
    let buffer = writer.DetachBuffer().map_err(fail)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        image.width as i32,
        image.height as i32,
    )
    .map_err(fail)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(fail)?
        .join()
        .map_err(fail)?;
    let mut out = OcrRead::default();
    for line in result.Lines().map_err(fail)? {
        let text = line.Text().map_err(fail)?.to_string();
        let index = out.lines.len();
        let mut words = Vec::new();
        let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for w in line.Words().map_err(fail)? {
            let rc = w.BoundingRect().map_err(fail)?;
            l = l.min(f64::from(rc.X));
            t = t.min(f64::from(rc.Y));
            r = r.max(f64::from(rc.X + rc.Width));
            b = b.max(f64::from(rc.Y + rc.Height));
            words.push(OcrWord {
                text: w.Text().map_err(fail)?.to_string(),
                left: f64::from(rc.X),
                top: f64::from(rc.Y),
                width: f64::from(rc.Width),
                height: f64::from(rc.Height),
                line: index,
            });
        }
        if l <= r && t <= b {
            out.lines.push(OcrLine {
                text,
                left: l,
                top: t,
                width: r - l,
                height: b - t,
            });
            out.words.extend(words);
        }
    }
    Ok(out)
}
