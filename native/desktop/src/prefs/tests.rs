use super::*;
use tempfile::tempdir;

#[test]
fn normalizes_android_endpoints() {
    assert_eq!(normalize_ip("192.168.001.2").unwrap(), "192.168.1.2");
    assert_eq!(
        normalize_ip("[fe80::1%wlan0]").unwrap(),
        "fe80:0:0:0:0:0:0:1%wlan0"
    );
    for input in [
        "example.com",
        "256.0.0.1",
        "127.0.0.1:5555",
        "a:::b",
        "::1%",
    ] {
        assert!(normalize_ip(input).is_err());
    }
    for input in ["", "+1", "65536", "0"] {
        assert!(normalize_port(input).is_err());
    }
}

#[test]
fn reload_and_filtered_order() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let mut keys = Vec::new();
    for (i, name) in ["A", "B", "C"].iter().enumerate() {
        let data = json!({"ip":format!("10.0.0.{}",i+1),"port":5555,"name":name,"site":"一楼"});
        let result = update(dir, "saveDevice", &data).unwrap();
        keys.push(result["selected"].clone());
    }
    let duplicate = json!({"ip":"10.0.0.001","port":"05555","name":"重复"});
    assert_eq!(
        update(dir, "saveDevice", &duplicate).unwrap()["selected"],
        keys[0]
    );
    update(
        dir,
        "reorderDevices",
        &json!({"ids":[keys[2],"deleted",keys[0]]}),
    )
    .unwrap();
    update(
        dir,
        "markConnected",
        &json!({"id":keys[0],"model":"Android"}),
    )
    .unwrap();
    update(
        dir,
        "saveCommand",
        &json!({"name":"脚本","text":"echo 📱\necho 中文","tag":" 常用 "}),
    )
    .unwrap();
    update(
        dir,
        "settings",
        &json!({"panelGroup":"设备信息","expanded":false}),
    )
    .unwrap();
    let loaded = view(&read(dir).unwrap());
    assert_eq!(loaded["panelGroups"]["设备信息"], false);
    let devices = loaded["devices"].as_array().unwrap();
    assert_eq!(
        devices
            .iter()
            .map(|d| d["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["C", "B", "A"]
    );
    assert_eq!(devices[2]["site"], "一楼");
    assert_eq!(devices[2]["model"], "Android");
    assert_eq!(loaded["commands"][0]["text"], "echo 📱\necho 中文");
    assert_eq!(loaded["commands"][0]["tag"], "常用");
}

#[test]
fn failed_edits_preserve_original_bytes() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("desk.properties");
    for original in [
        "version=99\nfuture=original",
        "version=1\ndevice.x.name=incomplete",
        "version=1\ncolorMode=dark",
    ] {
        fs::write(&path, original).unwrap();
        assert!(update(temp.path(), "saveDevice", &json!({"ip":"bad","port":5555})).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}

#[test]
fn validates_before_sync_and_keeps_host_settings_local() {
    let mut p = properties::parse(b"version=1\nlanguage=en\ndav.secret=example\ndeviceGrouping=site\ndevice.x.name=A\ndevice.x.ip=10.0.0.1\ndevice.x.port=5555\ndevice.x.digest=local\ncommand.c.name=ls\ncommand.c.text=ls\ncommand.c.order=0").unwrap();
    let bytes = sync::export(&p).unwrap();
    let mut exported = properties::parse(&bytes).unwrap();
    for key in ["language", "dav.secret", "device.x.digest"] {
        assert!(!exported.contains_key(key));
    }
    assert_eq!(exported["device.x.order"], "0");
    let preview = sync::preview(bytes.as_slice(), &p).unwrap();
    assert_eq!(preview["devices"], 1);
    assert_eq!(preview["commands"], 1);
    p.insert("device.x.name".into(), "changed".into());
    assert!(sync::apply(&mut p, text(&preview, "token")).is_err());
    let preview = sync::preview(bytes.as_slice(), &p).unwrap();
    assert!(sync::apply(&mut p, "invalid").is_err());
    sync::apply(&mut p, text(&preview, "token")).unwrap();
    assert_eq!(p["device.x.digest"], "local");
    assert_eq!(p["dav.secret"], "example");
    assert_eq!(p["language"], "en");

    exported.remove("command.c.order");
    assert!(sync::preview(properties::encode(&exported).as_slice(), &p).is_err());
    exported.insert("format".into(), "RProbeDesk/2".into());
    exported.insert("device.x.digest".into(), "untrusted".into());
    assert!(sync::preview(properties::encode(&exported).as_slice(), &p).is_err());
    exported.remove("device.x.digest");
    exported.insert("device.x.port".into(), "45000".into());
    let preview = sync::preview(properties::encode(&exported).as_slice(), &p).unwrap();
    sync::apply(&mut p, text(&preview, "token")).unwrap();
    assert!(!p.contains_key("device.x.digest"));
    assert_eq!(p["command.c.order"], "0");

    exported.insert("format".into(), "RProbeDesk/1".into());
    exported.remove("deviceGrouping");
    exported.remove("device.x.order");
    let preview = sync::preview(properties::encode(&exported).as_slice(), &p).unwrap();
    sync::apply(&mut p, text(&preview, "token")).unwrap();
    assert_eq!(p["deviceGrouping"], "site");
    assert_eq!(p["device.x.order"], "0");
}
