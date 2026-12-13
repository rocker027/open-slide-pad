//! 只解碼有界的單張 PNG 或 ICO 點陣圖。重畫到新的 RGBA 緩衝區後才交給控制頁。
use objc2::AnyThread;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext,
};
use objc2_foundation::{
    NSData, NSDataBase64EncodingOptions, NSDictionary, NSPoint, NSRect, NSSize,
};
use std::ptr;

const EDGE: usize = 48;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

struct Raster {
    data: Vec<u8>,
    width: usize,
    height: usize,
}

fn png(bytes: &[u8]) -> Option<Raster> {
    let mut rest = bytes.strip_prefix(PNG_MAGIC)?;
    if rest.get(..8)? != b"\0\0\0\rIHDR" {
        return None;
    }
    let width = u32::from_be_bytes(rest.get(8..12)?.try_into().ok()?) as usize;
    let height = u32::from_be_bytes(rest.get(12..16)?.try_into().ok()?) as usize;
    if !(1..=512).contains(&width) || !(1..=512).contains(&height) {
        return None;
    }
    // 丟棄動畫、文字、色彩描述檔等附屬區塊，避免解析不必要的壓縮資料。
    let mut data = PNG_MAGIC.to_vec();
    let mut has_pixels = false;
    loop {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let (chunk, next) = rest.split_at_checked(len.checked_add(12)?)?;
        match &chunk[4..8] {
            b"IHDR" if data.len() == PNG_MAGIC.len() => data.extend_from_slice(chunk),
            b"PLTE" | b"tRNS" if len <= 768 && !has_pixels => data.extend_from_slice(chunk),
            b"IDAT" => {
                has_pixels = true;
                data.extend_from_slice(chunk);
            }
            b"IEND" if len == 0 && has_pixels && next.is_empty() => {
                data.extend_from_slice(chunk);
                return Some(Raster {
                    data,
                    width,
                    height,
                });
            }
            kind if kind[0].is_ascii_lowercase() => (),
            _ => return None,
        }
        rest = next;
    }
}

fn ico(bytes: &[u8]) -> Option<Raster> {
    if bytes.get(..4)? != b"\0\0\x01\0" {
        return None;
    }
    let count = u16::from_le_bytes(bytes.get(4..6)?.try_into().ok()?) as usize;
    if !(1..=64).contains(&count) {
        return None;
    }
    let end = 6 + count * 16;
    let dimension = |value| if value == 0 { 256 } else { value as usize };
    let mut entries = bytes.get(6..end)?.as_chunks::<16>().0.to_vec();
    // 優先 48px，只有小圖時用最大的一張。解碼器永遠看不到未檢查的其他圖層。
    entries.sort_by_key(|entry| {
        let size = dimension(entry[0]);
        (size < EDGE, size.abs_diff(EDGE))
    });
    entries.into_iter().find_map(|entry| {
        let width = dimension(entry[0]);
        let height = dimension(entry[1]);
        let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let from = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        if from < end {
            return None;
        }
        let frame = bytes.get(from..from.checked_add(len)?)?;
        if frame.starts_with(PNG_MAGIC) {
            return png(frame).filter(|p| (p.width, p.height) == (width, height));
        }
        // ICO 中的 BITMAPINFOHEADER 高度含 AND 遮罩。僅接受未壓縮的標準色盤或 RGB。
        let header = frame.get(..40)?;
        let field = |i: usize| u32::from_le_bytes(header[i..i + 4].try_into().unwrap()) as usize;
        let bits = u16::from_le_bytes([header[14], header[15]]) as usize;
        if field(0) != 40
            || field(4) != width
            || field(8) != height * 2
            || header[12..14] != [1, 0]
            || !matches!(bits, 1 | 4 | 8 | 24 | 32)
            || field(16) != 0
            || field(20) > len
            || field(32) > 256
        {
            return None;
        }
        let colors = if bits <= 8 && field(32) == 0 {
            1 << bits
        } else {
            field(32)
        };
        if len < 40 + colors * 4 + (width * bits).div_ceil(32) * 4 * height {
            return None;
        }
        let mut data = b"\0\0\x01\0\x01\0".to_vec();
        data.extend_from_slice(&entry[..12]);
        data.extend_from_slice(&22_u32.to_le_bytes());
        data.extend_from_slice(frame);
        Some(Raster {
            data,
            width,
            height,
        })
    })
}

pub(super) fn normalize(bytes: &[u8]) -> Option<String> {
    if bytes.len() > super::MAX_DOWNLOAD {
        return None;
    }
    let raster = png(bytes).or_else(|| ico(bytes))?;
    let source = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&raster.data))?;
    if source.pixelsWide() != raster.width as isize || source.pixelsHigh() != raster.height as isize
    {
        return None;
    }
    // SAFETY: 空 planes 指標由 AppKit 配置每列 EDGE * 4 bytes 的 8 位元 RGBA 圖片。
    let target = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), ptr::null_mut(), EDGE as isize, EDGE as isize,
            8, 4, true, false, NSDeviceRGBColorSpace, (EDGE * 4) as isize, 32,
        )?
    };
    let bitmap = ptr::NonNull::new(target.bitmapData())?;
    // SAFETY: 這是剛建立的 RGBA 圖片，尚無其他讀寫者。透明像素不可帶出未初始化的內容。
    unsafe { bitmap.as_ptr().write_bytes(0, EDGE * EDGE * 4) };
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&target)?;
    let scale = EDGE as f64 / raster.width.max(raster.height) as f64;
    let size = NSSize::new(raster.width as f64 * scale, raster.height as f64 * scale);
    let point = NSPoint::new(
        (EDGE as f64 - size.width) / 2.0,
        (EDGE as f64 - size.height) / 2.0,
    );
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    let drawn = source.drawInRect(NSRect::new(point, size));
    NSGraphicsContext::restoreGraphicsState_class();
    if !drawn {
        return None;
    }
    // SAFETY: 空的型別化 properties 字典只使用系統預設的 PNG 編碼設定。
    let clean = unsafe {
        target
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?
    };
    if clean.length() > 24 * 1024 {
        return None;
    }
    Some(
        clean
            .base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty())
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::OPENAI_ICON;
    use super::*;
    use objc2_foundation::{NSDataBase64DecodingOptions, NSString};

    fn wrap_ico(image: &[u8], size: u8) -> Vec<u8> {
        let mut bytes = b"\0\0\x01\0\x01\0".to_vec();
        bytes.extend([size, size, 0, 0, 1, 0, 32, 0]);
        bytes.extend((image.len() as u32).to_le_bytes());
        bytes.extend(22u32.to_le_bytes());
        bytes.extend(image);
        bytes
    }

    #[test]
    fn returns_only_small_rasterized_png() {
        let result = normalize(OPENAI_ICON).unwrap();
        assert_eq!(normalize(&wrap_ico(OPENAI_ICON, 48)), Some(result.clone()));
        let bytes = NSData::initWithBase64EncodedString_options(
            NSData::alloc(),
            &NSString::from_str(&result),
            NSDataBase64DecodingOptions::empty(),
        )
        .unwrap()
        .to_vec();
        let raster = png(&bytes).unwrap();
        assert_eq!((raster.width, raster.height), (EDGE, EDGE));
        assert!(bytes.len() < 24 * 1024 && bytes.len() > 200);
    }

    #[test]
    fn ico_isolates_one_checked_bitmap_and_skips_invalid_entries() {
        let mut dib = vec![0; 40 + 16 * 16 * 4 + 16 * 4];
        dib[0] = 40;
        dib[4] = 16;
        dib[8] = 32;
        dib[12] = 1;
        dib[14] = 32;
        dib[40..40 + 16 * 16 * 4].fill(255);
        let single = wrap_ico(&dib, 16);
        assert!(normalize(&single).is_some());
        let mut multi = single.clone();
        multi[4] = 2;
        multi.splice(6..6, [255; 16]);
        multi[6..8].fill(48);
        multi[34..38].copy_from_slice(&38u32.to_le_bytes());
        assert_eq!(normalize(&multi), normalize(&single));
        multi[42..46].fill(255);
        assert!(ico(&multi).is_none());
        multi[4..6].fill(255);
        assert!(ico(&multi).is_none());
    }

    #[test]
    fn rejects_bad_frames_before_decoding() {
        let mut large = OPENAI_ICON.to_vec();
        large[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut overflow = wrap_ico(OPENAI_ICON, 48);
        overflow[14..22].fill(255);
        for input in [
            b"<svg/>".to_vec(),
            b"<!DOCTYPE html>".to_vec(),
            large,
            overflow,
            wrap_ico(OPENAI_ICON, 16),
            OPENAI_ICON[..OPENAI_ICON.len() - 1].to_vec(),
            vec![1; super::super::MAX_DOWNLOAD + 1],
        ] {
            assert!(normalize(&input).is_none());
        }
        let ico = wrap_ico(OPENAI_ICON, 48);
        for end in 0..ico.len() {
            assert!(super::ico(&ico[..end]).is_none());
        }
    }
}
