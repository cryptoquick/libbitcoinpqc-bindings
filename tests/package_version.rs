use bitcoinpqc::VERSION;

#[test]
fn consumer_reads_crate_version() {
    println!("rust bitcoinpqc {VERSION}");
    assert_eq!(VERSION, "0.5.0");
}
