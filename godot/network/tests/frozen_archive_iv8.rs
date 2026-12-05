use std::io::Cursor;
use std::path::PathBuf;

use binrw::BinRead;
use cascette_client_storage::{index::IndexManager, storage::ArchiveManager};
use cascette_crypto::{ContentKey, EncodingKey};
use cascette_formats::blte::{BlteFile, CompressionMode};
use osso_asset_resolver::FrozenArchiveReader;

// Retail 12.1.5.70448, FDID 7711877 (BLP), one of the 274 P4 IV8 failures.
// Source keys and decoded size match the frozen root/encoding records.
const EKEY: &str = "ff7fc1756739b03da68b0c29043d0b73";
const CKEY: &str = "37ed29efbd2943a8ca60a0227255e1c3";
const DECODED_SIZE: usize = 175_972;

#[test]
#[ignore = "requires local CASC archives and external TACT keys"]
fn frozen_archive_reads_real_iv8_texture() {
    let archives = PathBuf::from(std::env::var_os("CASC_IV8_ARCHIVES").expect("CASC archive dir"));
    let keys = PathBuf::from(std::env::var_os("CASC_IV8_KEYS").expect("external TACT keys file"));
    let encoding_key = EncodingKey::from_hex(EKEY).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let mut indices = IndexManager::new(&archives);
    let mut storage = ArchiveManager::new(&archives);
    runtime.block_on(indices.load_all()).unwrap();
    runtime.block_on(storage.open_all()).unwrap();
    let entry = indices.lookup(&encoding_key).expect("local FDID 7711877");
    let raw = storage
        .read_raw(entry.archive_id(), entry.archive_offset(), entry.size)
        .unwrap();
    assert_eq!(&raw[30..34], b"BLTE");
    let file = BlteFile::read_be(&mut Cursor::new(&raw[30..])).unwrap();
    assert!(file.chunks.iter().any(|chunk| {
        chunk.mode == CompressionMode::Encrypted
            && chunk.data.first() == Some(&8)
            && chunk.data.get(9) == Some(&8)
            && chunk.data.get(18) == Some(&b'S')
    }));
    let reader = FrozenArchiveReader::open(&archives, Some(&keys)).unwrap();
    let key = std::array::from_fn(|i| u8::from_str_radix(&EKEY[2 * i..2 * i + 2], 16).unwrap());
    let bytes = reader.read_encoding_key(key).unwrap();
    assert_eq!(bytes.len(), DECODED_SIZE);
    assert_eq!(ContentKey::from_data(&bytes).to_string(), CKEY);
    println!("FDID 7711877: decoded {DECODED_SIZE} bytes from IV8 BLTE, CKey {CKEY}");
}
