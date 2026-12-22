// One test so the global unit choice is not raced by another test.
#[test]
fn sizes_in_binary_or_decimal_units() {
    use files_core::columns::human_size;
    use files_core::footprint::human;
    files_core::units::set_si(false);
    assert_eq!(human_size(1536), "1.5 KiB");
    assert_eq!(human(3.0 * 1024.0 * 1024.0), "3.0 MiB");
    files_core::units::set_si(true);
    assert_eq!(human_size(1500), "1.5 kB");
    assert_eq!(human_size(2_000_000), "2.0 MB");
    assert_eq!(human(3_000_000.0), "3.0 MB");
    files_core::units::set_si(false);
}
