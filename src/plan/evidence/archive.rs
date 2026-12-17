use rawzip::{CompressionMethod, ZipArchive, ZipFileHeaderRecord, ZipSliceEntry};
use std::collections::BTreeMap;

pub(super) fn read(
    bytes: &[u8],
    entry_limit: u64,
    total_limit: u64,
) -> Option<BTreeMap<String, Vec<u8>>> {
    let archive = ZipArchive::from_slice(bytes).ok()?;
    let mut entries = archive.entries();
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    while let Some(entry) = entries.next_entry().ok()? {
        let path = entry.file_path();
        let name = std::str::from_utf8(path.as_bytes()).ok()?;
        let size = entry.uncompressed_size_hint();
        total = total.checked_add(size)?;
        if size > entry_limit || total > total_limit || files.contains_key(name) {
            return None;
        }
        let local = archive.get_entry(entry.wayfinder()).ok()?;
        if local.compressed_data_range().1 > archive.directory_offset()
            || !consistent(&entry, &local)
        {
            return None;
        }
        let data = decode(entry.compression_method(), local.data(), size as usize)?;
        if rawzip::crc32(&data) != entry.crc32() {
            return None;
        }
        files.insert(name.to_owned(), data);
    }
    (files.len() as u64 == archive.entries_hint()).then_some(files)
}

fn consistent(entry: &ZipFileHeaderRecord<'_>, local: &ZipSliceEntry<'_>) -> bool {
    let header = local.local_header();
    let flags = entry.flags();
    if flags.is_encrypted()
        || flags.has_strong_encryption()
        || flags.is_masked()
        || entry.mode().is_symlink()
        || header.flags() != flags
        || header.file_path().as_bytes() != entry.file_path().as_bytes()
        || header.compression_method() != entry.compression_method()
    {
        return false;
    }
    let expected = (
        entry.crc32(),
        entry.compressed_size_hint(),
        entry.uncompressed_size_hint(),
    );
    let declared = (
        header.crc32(),
        header.compressed_size_hint(),
        header.uncompressed_size_hint(),
    );
    match local.data_descriptor() {
        Ok(Some(descriptor)) => {
            (declared.0 == 0 || declared.0 == expected.0)
                && (declared.1 == 0 || declared.1 == expected.1)
                && (declared.2 == 0 || declared.2 == expected.2)
                && (
                    descriptor.crc32(),
                    descriptor.compressed_size(),
                    descriptor.uncompressed_size(),
                ) == expected
        }
        Ok(None) => declared == expected,
        Err(_) => false,
    }
}

fn decode(method: CompressionMethod, compressed: &[u8], size: usize) -> Option<Vec<u8>> {
    match method {
        CompressionMethod::STORE if compressed.len() == size => Some(compressed.to_vec()),
        CompressionMethod::DEFLATE => {
            let mut data = vec![0; size + 1];
            let mut decoder = flate2::Decompress::new(false);
            let status = decoder
                .decompress(compressed, &mut data, flate2::FlushDecompress::Finish)
                .ok()?;
            if status != flate2::Status::StreamEnd
                || decoder.total_in() != compressed.len() as u64
                || decoder.total_out() != size as u64
            {
                return None;
            }
            data.truncate(size);
            Some(data)
        }
        _ => None,
    }
}
