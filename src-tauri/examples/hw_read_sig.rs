//! Hardware check (read-only): Read_Sig plain and inside a key-0 session on the
//! tag on the first PC/SC reader. `cargo run --example hw_read_sig`
use ntag424_studio_lib::ntag::{commands, model::CryptoMode, session};
use ntag424_studio_lib::reader::ReaderManager;

fn main() {
    let mut rm = ReaderManager::new();
    let readers = rm.list().expect("list readers");
    let name = readers
        .iter()
        .find(|r| !r.name.to_uppercase().contains("SAM"))
        .map(|r| r.name.clone());
    rm.connect(name).expect("connect");
    let mut t = rm.transport().expect("card on the reader");
    commands::select_ndef_app(&mut t).expect("select");
    println!(
        "plain Read_Sig: {:?}",
        commands::read_sig(&mut t, None).map(hex)
    );
    let mut s = session::authenticate_first(&mut t, 0, &[0u8; 16], CryptoMode::Aes)
        .expect("auth key 0 (zeros)");
    println!(
        "session Read_Sig: {:?}",
        commands::read_sig(&mut t, Some(&mut s)).map(hex)
    );
}

fn hex(b: Vec<u8>) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}
