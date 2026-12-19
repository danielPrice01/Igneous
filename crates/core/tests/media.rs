use igneous_core::preview::{analyze, png, Block};
use igneous_core::workspace::Workspace;
use std::fs;

#[test]
fn reader_rows_preserve_source_mapping() {
    let doc = analyze("---\r\ntitle: a\r\n---\r\n# Title\n\n~~~lua\n![fake](bad.png)\n~~~\n\n| H |\n|---|\n| C |\n\n$x^2$\n\n![real](p%20x.png)\n");
    assert_eq!(doc.rows[0], Block::Metadata);
    assert_eq!(doc.rows[3], Block::Heading);
    assert_eq!(doc.rows[6], Block::Code);
    assert_eq!(doc.rows[11], Block::Table);
    assert_eq!(doc.rows[13], Block::Math);
    assert_eq!(doc.images, vec![(16, "p%20x.png".to_owned())]);
    assert!(analyze("---\n![fake](x.png)").images.is_empty());
    assert!(analyze("").rows.is_empty());
}

#[test]
fn local_png_is_bounded_and_confined() {
    let root = std::env::temp_dir().join(format!("igneous-media-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let ws = Workspace::resolve(&root, Some(&root), None).unwrap();
    let bytes=b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90wS\xde\x00\x00\x00\x0cIDATx\x9cc```\x00\x00\x00\x04\x00\x01\xf6\x178U\x00\x00\x00\x00IEND\xaeB`\x82";
    fs::write(root.join("p x.png"), bytes).unwrap();
    assert_eq!(png(&ws, "notes/x.md", "../p%20x.png").unwrap(), bytes);
    for target in [
        "../p%20x.png",
        "https://host/p.png",
        "/p.png",
        "//host/p.png",
        "C:/p.png",
        "%2e%2e/p.png",
        "p%2Fx.png",
        "p.png:ads.png",
        "missing.png",
    ] {
        assert!(png(&ws, "x.md", target).is_none(), "{target}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("p x.png"), root.join("alias.png")).unwrap();
        assert!(png(&ws, "x.md", "alias.png").is_none());
    }
    for bad in [vec![0; 1024 * 1024 + 1], b"no png".to_vec(), {
        let mut huge = bytes.to_vec();
        huge[16] = 127;
        huge
    }] {
        fs::write(root.join("x.png"), bad).unwrap();
        assert!(png(&ws, "x.md", "x.png").is_none());
    }
    fs::remove_dir_all(root).unwrap();
}
