use laks_storage::pkginfo::{Distribution, DistributionType, FileFormatVersion};

#[test]
fn test_parse_wheel() {
    let dist = Distribution::new("tests/fixtures/build-0.4.0-py2.py3-none-any.whl").unwrap();
    assert_eq!(dist.r#type(), DistributionType::Wheel);
    let metadata = dist.metadata();
    assert_eq!(metadata.metadata_version, FileFormatVersion::V2_1);
    assert_eq!(metadata.name, "build");
    assert!(metadata.home_page.is_none());
    assert!(metadata.download_url.is_none());
    assert_eq!(dist.python_version(), "py2.py3");
}

#[test]
fn test_parse_distributions_from_bytes() {
    let distributions: [(&str, &[u8], DistributionType, &str); 4] = [
        (
            "build-0.4.0-py2.py3-none-any.whl",
            include_bytes!("fixtures/build-0.4.0-py2.py3-none-any.whl"),
            DistributionType::Wheel,
            "py2.py3",
        ),
        (
            "build-0.4.0-py3.9.egg",
            include_bytes!("fixtures/build-0.4.0-py3.9.egg"),
            DistributionType::Egg,
            "py3.9",
        ),
        (
            "build-0.4.0.zip",
            include_bytes!("fixtures/build-0.4.0.zip"),
            DistributionType::SDist,
            "source",
        ),
        (
            "build-0.4.0.tar.gz",
            include_bytes!("fixtures/build-0.4.0.tar.gz"),
            DistributionType::SDist,
            "source",
        ),
    ];

    for (filename, content, expected_type, expected_python_version) in distributions {
        let dist = Distribution::from_bytes(filename, content).unwrap();

        assert_eq!(dist.r#type(), expected_type);
        assert_eq!(dist.metadata().name, "build");
        assert_eq!(dist.python_version(), expected_python_version);
    }
}

#[test]
fn test_parse_wheel_with_vendored_pkgs() {
    let dist = Distribution::new("tests/fixtures/py-1.11.0-py2.py3-none-any.whl").unwrap();
    assert_eq!(dist.r#type(), DistributionType::Wheel);
    let metadata = dist.metadata();
    assert_eq!(metadata.metadata_version, FileFormatVersion::V2_1);
    assert_eq!(metadata.name, "py");
    assert_eq!(dist.python_version(), "py2.py3");
}

#[test]
fn test_parse_egg() {
    let dist = Distribution::new("tests/fixtures/build-0.4.0-py3.9.egg").unwrap();
    assert_eq!(dist.r#type(), DistributionType::Egg);
    let metadata = dist.metadata();
    assert_eq!(metadata.metadata_version, FileFormatVersion::V2_1);
    assert_eq!(metadata.name, "build");
    assert!(metadata.home_page.is_none());
    assert!(metadata.download_url.is_none());
    assert_eq!(dist.python_version(), "py3.9");
}

#[test]
fn test_parse_sdist_zip() {
    let dist = Distribution::new("tests/fixtures/build-0.4.0.zip").unwrap();
    assert_eq!(dist.r#type(), DistributionType::SDist);
    let metadata = dist.metadata();
    assert_eq!(metadata.metadata_version, FileFormatVersion::V2_1);
    assert_eq!(metadata.name, "build");
    assert!(metadata.home_page.is_none());
    assert!(metadata.download_url.is_none());
    assert_eq!(dist.python_version(), "source");
}

#[test]
fn test_parse_sdist_tar_gz() {
    let dist = Distribution::new("tests/fixtures/build-0.4.0.tar.gz").unwrap();
    assert_eq!(dist.r#type(), DistributionType::SDist);
    let metadata = dist.metadata();
    assert_eq!(metadata.metadata_version, FileFormatVersion::V2_1);
    assert_eq!(metadata.name, "build");
    assert_eq!(metadata.author.as_deref(), Some("Filipe Laíns"));
    assert!(metadata.home_page.is_none());
    assert!(metadata.download_url.is_none());
    assert_eq!(dist.python_version(), "source");
}
