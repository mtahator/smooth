//! The words in a picture, read by the recogniser Windows carries. Nothing leaves the PC.
use windows::core::HSTRING;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::{FileAccessMode, StorageFile};

/// Line by line what is written in the picture; empty when nothing is. `None` when it could not be
/// looked at, so it can be tried again another time.
pub fn read(path: &str) -> Option<String> {
    look(path).ok()
}

fn look(path: &str) -> windows::core::Result<String> {
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.replace('/', "\\")))?.join()?;
    let stream = file.OpenAsync(FileAccessMode::Read)?.join()?;
    let picture = BitmapDecoder::CreateAsync(&stream)?.join()?;
    // The recogniser has a largest size it takes.
    let (w, h) = (picture.PixelWidth()?, picture.PixelHeight()?);
    let k = (OcrEngine::MaxImageDimension()? as f64 / w.max(h).max(1) as f64).min(1.0);
    let shrink = BitmapTransform::new()?;
    shrink.SetScaledWidth((w as f64 * k) as u32)?;
    shrink.SetScaledHeight((h as f64 * k) as u32)?;
    let bitmap = picture
        .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &shrink, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?
        .join()?;
    let lines = engine.RecognizeAsync(&bitmap)?.join()?.Lines()?;
    let mut out = vec![];
    for line in lines {
        out.push(line.Text()?.to_string());
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests {
    /// `SMOOTH_OCR=picture.png cargo test -p smooth-platform reads_a_picture -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_a_picture() {
        let path = std::env::var("SMOOTH_OCR").expect("SMOOTH_OCR names a picture");
        let text = super::read(&path).expect("it could be read");
        println!("{text}");
        assert!(!text.is_empty());
    }
}