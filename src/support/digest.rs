use sha2::{Digest, Sha256};

/// The SHA-256 of some bytes in hexadecimal: how a token is kept (never the token itself) and how
/// a backup's files are checked.
pub fn sha256(bytes: impl AsRef<[u8]>) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The SHA-256 of a file, read in pieces so a large database is never held in memory.
pub fn sha256_file(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut piece = [0_u8; 64 * 1024];

    loop {
        let read = file.read(&mut piece)?;

        if read == 0 {
            break;
        }
        hasher.update(&piece[..read]);
    }

    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}
