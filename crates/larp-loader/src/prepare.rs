//! Turns a title's image into something the Windows loader maps but does
//! not run. Pure byte manipulation, so it is testable on any host.

use larp_pe::layout::{self, dir, dll_flags, file_flags};
use larp_pe::{ImageInfo, PeError};

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error(transparent)]
    Pe(#[from] PeError),
    #[error("cannot patch image: {0}")]
    Patch(&'static str),
}

/// A patched copy of an image plus everything we need from the original.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    /// Parsed from the *original* bytes: imports, TLS callbacks and entry
    /// point as the title expects them.
    pub info: ImageInfo,
    /// The patched bytes to hand to the Windows loader.
    pub bytes: Vec<u8>,
    /// BLAKE3 of the original bytes: identifies the exact build.
    pub original_hash: blake3::Hash,
}

impl PreparedImage {
    /// Like [`prepare`], but reuse the caller's buffer for the patched image.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, PrepareError> {
        let info = ImageInfo::parse(&bytes)?;
        patch(bytes, info)
    }

    /// File name for the patched copy, unique per original build.
    pub fn file_name(&self) -> String {
        format!("larp-image-{}.dll", &self.original_hash.to_hex()[..16])
    }
}

/// Produces the patched copy. The changes are:
///
/// * `IMAGE_FILE_DLL` set, entry point cleared: the OS maps it like a DLL
///   and calls nothing;
/// * import directory points to its empty terminator and the bound-import
///   directory is cleared: we bind the original slots using `info.imports`;
/// * TLS callback pointer cleared: the OS still allocates static TLS for
///   the image, but callbacks only run when we call them (after binding);
///   its base relocation is made a no-op so the 0 survives a rebase;
/// * `FORCE_INTEGRITY` cleared, checksum zeroed: the copy is unsigned.
pub fn prepare(original: &[u8]) -> Result<PreparedImage, PrepareError> {
    let info = ImageInfo::parse(original)?;
    patch(original.to_vec(), info)
}

fn patch(mut bytes: Vec<u8>, info: ImageInfo) -> Result<PreparedImage, PrepareError> {
    let original_hash = blake3::hash(&bytes);

    let fh = layout::file_header_offset(&bytes).ok_or(PrepareError::Patch("no file header"))?;
    let opt =
        layout::optional_header_offset(&bytes).ok_or(PrepareError::Patch("no optional header"))?;

    let characteristics = info.characteristics | file_flags::DLL;
    write_u16(
        &mut bytes,
        fh + layout::FILE_HEADER_CHARACTERISTICS,
        characteristics,
    )?;
    write_u32(&mut bytes, opt + layout::OPT_ADDRESS_OF_ENTRY_POINT, 0)?;
    write_u32(&mut bytes, opt + layout::OPT_CHECKSUM, 0)?;
    let dll_characteristics = info.dll_characteristics & !dll_flags::FORCE_INTEGRITY;
    write_u16(
        &mut bytes,
        opt + layout::OPT_DLL_CHARACTERISTICS,
        dll_characteristics,
    )?;

    // Windows 10 assigns static TLS to the prepared DLL when its empty
    // import table is present. The parser has already walked one descriptor
    // per module up to the null terminator, regardless of the recorded Size.
    if let Some(at) = layout::data_directory_offset(&bytes, dir::IMPORT) {
        let rva = layout::read_u32(&bytes, at).ok_or(PrepareError::Patch("no import RVA"))?;
        if rva != 0 {
            let terminator = u32::try_from(info.imports.len())
                .ok()
                .and_then(|count| count.checked_mul(IMPORT_DESCRIPTOR_SIZE))
                .and_then(|offset| rva.checked_add(offset))
                .ok_or(PrepareError::Patch("import terminator RVA overflow"))?;
            write_u32(&mut bytes, at, terminator)?;
            write_u32(&mut bytes, at + 4, IMPORT_DESCRIPTOR_SIZE)?;
        }
    }
    if let Some(at) = layout::data_directory_offset(&bytes, dir::BOUND_IMPORT) {
        write(&mut bytes, at, &[0; layout::DATA_DIRECTORY_SIZE])?;
    }

    if let Some(tls) = &info.tls
        && tls.callbacks_va != 0
    {
        let at = info
            .rva_to_file_offset(tls.directory_rva)
            .ok_or(PrepareError::Patch("TLS directory is not file-backed"))?;
        write_u64(
            &mut bytes,
            at as usize + layout::TLS64_ADDRESS_OF_CALLBACKS,
            0,
        )?;
        // The field's base relocation would turn the 0 into `delta` whenever
        // the loader maps the copy away from its preferred base (Wine always
        // does for DYNAMIC_BASE images), and the loader then reads callbacks
        // from there. Make that entry a no-op.
        let field_rva = tls
            .directory_rva
            .checked_add(layout::TLS64_ADDRESS_OF_CALLBACKS as u32);
        for (entry, target) in dir64_relocations(&bytes, &info) {
            if Some(target) == field_rva {
                write_u16(&mut bytes, entry, 0)?; // IMAGE_REL_BASED_ABSOLUTE
            }
        }
    }

    Ok(PreparedImage {
        info,
        bytes,
        original_hash,
    })
}

/// Size of an IMAGE_IMPORT_DESCRIPTOR in the PE file.
const IMPORT_DESCRIPTOR_SIZE: u32 = 20;

/// Every `IMAGE_REL_BASED_DIR64` base relocation: (file offset of its entry,
/// RVA it patches). Empty if the image has no readable relocation table.
fn dir64_relocations(bytes: &[u8], info: &ImageInfo) -> Vec<(usize, u32)> {
    const DIR64: u16 = 10;
    let mut out = Vec::new();
    let Some(d) = layout::data_directory_offset(bytes, dir::BASERELOC) else {
        return out;
    };
    let (Some(rva), Some(size)) = (layout::read_u32(bytes, d), layout::read_u32(bytes, d + 4))
    else {
        return out;
    };
    let Some(start) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
        return out;
    };
    let (mut at, end) = (start as usize, start as usize + size as usize);
    while at + 8 <= end {
        let (Some(page), Some(block)) =
            (layout::read_u32(bytes, at), layout::read_u32(bytes, at + 4))
        else {
            break;
        };
        let block = block as usize;
        if block < 8 || at + block > end {
            break;
        }
        for entry in (at + 8..at + block).step_by(2) {
            let Some(e) = bytes.get(entry..entry + 2) else {
                break;
            };
            let e = u16::from_le_bytes([e[0], e[1]]);
            // A sum past 4 GiB names nothing in an image.
            if e >> 12 == DIR64
                && let Some(target) = page.checked_add(u32::from(e & 0xFFF))
            {
                out.push((entry, target));
            }
        }
        at += block;
    }
    out
}

fn write_u16(bytes: &mut [u8], at: usize, v: u16) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u32(bytes: &mut [u8], at: usize, v: u32) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u64(bytes: &mut [u8], at: usize, v: u64) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write(bytes: &mut [u8], at: usize, v: &[u8]) -> Result<(), PrepareError> {
    bytes
        .get_mut(at..at + v.len())
        .ok_or(PrepareError::Patch("header field outside of file"))?
        .copy_from_slice(v);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE_BASE: u64 = 0x1_4000_0000;
    const OPT: usize = 0x58;
    /// Relocation section at RVA 0x2000 and file offset 0x600.
    const DATA: usize = 0x600;

    fn put(bytes: &mut [u8], at: usize, v: &[u8]) {
        bytes[at..at + v.len()].copy_from_slice(v);
    }
    fn u16_at(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([bytes[at], bytes[at + 1]])
    }

    /// A synthetic PE32+ image with separate TLS and relocation sections.
    /// The callback array remains in the second section even for a bad TLS RVA.
    fn image(tls_rva: u32, page: u32, entries: &[u16]) -> Vec<u8> {
        let mut b = vec![0u8; 0xA00];
        put(&mut b, 0, b"MZ");
        put(&mut b, 0x3C, &0x40u32.to_le_bytes());
        put(&mut b, 0x40, b"PE\0\0");
        put(&mut b, 0x44, &0x8664u16.to_le_bytes());
        put(&mut b, 0x46, &2u16.to_le_bytes());
        put(&mut b, 0x54, &0xF0u16.to_le_bytes());
        put(&mut b, OPT, &0x20Bu16.to_le_bytes());
        put(&mut b, OPT + 24, &IMAGE_BASE.to_le_bytes());
        put(&mut b, OPT + 56, &0x3000u32.to_le_bytes());
        put(&mut b, OPT + 108, &16u32.to_le_bytes());
        let size = 8 + 2 * entries.len() as u32;
        let mut directory = |index: usize, rva: u32, size: u32| {
            put(&mut b, OPT + 112 + 8 * index, &rva.to_le_bytes());
            put(&mut b, OPT + 116 + 8 * index, &size.to_le_bytes());
        };
        directory(dir::BASERELOC, 0x2000, size);
        directory(9, tls_rva, 40);
        for (i, rva, file) in [(0, tls_rva, 0x400u32), (1, 0x2000, DATA as u32)] {
            let at = OPT + 0xF0 + 40 * i;
            put(&mut b, at + 8, &0x200u32.to_le_bytes());
            put(&mut b, at + 12, &rva.to_le_bytes());
            put(&mut b, at + 16, &0x200u32.to_le_bytes());
            put(&mut b, at + 20, &file.to_le_bytes());
        }
        put(&mut b, 0x418, &(IMAGE_BASE + 0x2100).to_le_bytes());
        put(&mut b, DATA, &page.to_le_bytes());
        put(&mut b, DATA + 4, &size.to_le_bytes());
        for (i, entry) in entries.iter().enumerate() {
            put(&mut b, DATA + 8 + 2 * i, &entry.to_le_bytes());
        }
        b
    }

    #[test]
    fn owned_image_reuses_the_buffer_and_identifies_the_original() {
        let original = image(0x1000, 0x1000, &[0xa018, 0]);
        let hash = blake3::hash(&original);
        let copy = prepare(&original).unwrap();
        let ptr = original.as_ptr();
        let prepared = PreparedImage::from_bytes(original).unwrap();
        assert_eq!(prepared.bytes.as_ptr(), ptr);
        assert_eq!(prepared.bytes, copy.bytes);
        assert_eq!(prepared.original_hash, hash);
        assert_eq!(prepared.file_name(), copy.file_name());
        assert_eq!(prepared.info.tls.unwrap().callbacks_va, IMAGE_BASE + 0x2100);
        assert_eq!(layout::read_u64(&prepared.bytes, 0x418), Some(0));
    }

    #[test]
    fn only_the_callback_pointer_relocation_is_cleared() {
        let original = image(0x1000, 0x1000, &[0xa010, 0xa018, 0x3018, 0]);
        let prepared = prepare(&original).unwrap();
        assert_eq!(layout::read_u64(&prepared.bytes, 0x418), Some(0));
        assert_eq!(u16_at(&prepared.bytes, DATA + 8), 0xa010);
        assert_eq!(u16_at(&prepared.bytes, DATA + 10), 0);
        assert_eq!(u16_at(&prepared.bytes, DATA + 12), 0x3018);
        assert_eq!(prepared.info.tls.unwrap().callbacks_va, IMAGE_BASE + 0x2100);
    }

    #[test]
    fn overflowing_relocations_are_skipped_individually() {
        let original = image(0x1000, 0xffff_fff0, &[0xa010, 0xa008]);
        let prepared = prepare(&original).unwrap();
        assert_eq!(
            dir64_relocations(&original, &prepared.info),
            [(DATA + 10, 0xffff_fff8)]
        );
        assert_eq!(u16_at(&prepared.bytes, DATA + 8), 0xa010);
    }

    #[test]
    fn overflowing_tls_field_never_matches_a_low_relocation() {
        let original = image(0xffff_fff8, 0, &[0xa010, 0]);
        let prepared = prepare(&original).unwrap();
        assert_eq!(layout::read_u64(&prepared.bytes, 0x418), Some(0));
        assert_eq!(u16_at(&prepared.bytes, DATA + 8), 0xa010);
    }
}
