use super::{get, json, text, windows::dpapi, Props, Result, Value};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{blocking::Client, redirect::Policy, Method, Url};
use std::time::Duration;

const SERVER: &str = "https://dav.jianguoyun.com/dav/";
const ROOT: &str = "r-probe-desk-sync";

pub(super) fn view(p: &Props) -> Value {
    json!({
        "server": p.get("dav.server").map_or(SERVER, String::as_str),
        "account": get(p,"dav.account"),
        "root": p.get("dav.root").map_or(ROOT, String::as_str),
        "profile": p.get("dav.profile").map_or("default", String::as_str),
        "hasPassword": !get(p,"dav.secret").is_empty()
    })
}

pub(super) fn save(p: &mut Props, dav: &Value) -> Result<()> {
    let previous = view(p);
    for key in ["server", "account", "root", "profile"] {
        if let Some(value) = dav[key].as_str() {
            let value = value.trim();
            if key == "server" && !value.is_empty() {
                server_url(value)?;
            }
            // Never replay an existing password against a different server or user.
            if matches!(key, "server" | "account") && value != previous[key] {
                p.remove("dav.secret");
            }
            p.insert(format!("dav.{key}"), value.into());
        }
    }
    let password = text(dav, "password");
    if !password.is_empty() {
        p.insert(
            "dav.secret".into(),
            STANDARD.encode(dpapi(password.as_bytes(), true)?),
        );
    } else if dav["clearPassword"] == true {
        p.remove("dav.secret");
    }
    Ok(())
}

fn server_url(input: &str) -> Result<Url> {
    let url = Url::parse(input).map_err(|_| "请输入有效的 WebDAV 服务器地址")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("服务器地址不能包含凭据、查询参数或片段".into());
    }
    Ok(url)
}

pub(super) fn run(op: &str, data: &Value, p: &Props) -> Result<Value> {
    let mut config = p.clone();
    save(&mut config, &data["dav"])?;
    let dav = view(&config);
    let mut url = server_url(text(&dav, "server"))?;
    let account = text(&dav, "account");
    if account.trim().is_empty() || account.contains(':') || dav["hasPassword"] != true {
        return Err("请填写账户与应用密码".into());
    }
    let protected = STANDARD
        .decode(get(&config, "dav.secret"))
        .map_err(|_| "请重新输入应用密码")?;
    let password =
        String::from_utf8(dpapi(&protected, false)?).map_err(|_| "请重新输入应用密码")?;
    let client = Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| "无法创建 WebDAV 客户端")?;
    let request = |method: &str, url: &Url, bytes: Option<Vec<u8>>| {
        let mut req = client
            .request(Method::from_bytes(method.as_bytes()).unwrap(), url.clone())
            .basic_auth(account, Some(&password));
        if method == "PROPFIND" {
            req = req.header("Depth", "0");
        }
        if let Some(body) = bytes {
            req = req
                .header("Content-Type", "application/octet-stream")
                .body(body);
        }
        let response = req
            .send()
            .map_err(|_| "WebDAV 连接失败，请检查网络及服务器地址")?;
        let status = response.status().as_u16();
        match (method, status) {
            ("PROPFIND", 207) | ("MKCOL", 201 | 405) | ("PUT", 200..=299) | ("GET", 200) => {
                Ok(response)
            }
            (_, 401 | 403) => Err(format!("WebDAV 拒绝访问，请检查账户和权限 (HTTP {status})")),
            (_, 404) => Err("远程路径或同步配置不存在 (HTTP 404)".into()),
            _ => Err(format!("WebDAV 请求未完成 (HTTP {status})")),
        }
    };

    url.path_segments_mut().unwrap().pop_if_empty().push("");
    if op == "davTest" {
        request("PROPFIND", &url, None)?;
        return Ok(Value::Bool(true));
    }
    let root = text(&dav, "root").trim_matches('/');
    let parts = root.split('/').chain([text(&dav, "profile")]);
    let mut dirs = Vec::new();
    for part in parts {
        if part.trim().is_empty()
            || matches!(part, "." | "..")
            || part.contains(['/', '\\'])
            || part.chars().any(char::is_control)
        {
            return Err("请填写有效的远程目录和配置名".into());
        }
        url.path_segments_mut()
            .unwrap()
            .pop_if_empty()
            .push(part)
            .push("");
        dirs.push(url.clone());
    }
    url.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .push("workspace.properties");
    if op == "davDownload" {
        return super::sync::preview(request("GET", &url, None)?, p);
    }
    let bytes = super::sync::export(p)?;
    for dir in dirs {
        request("MKCOL", &dir, None)?;
    }
    request("PUT", &url, Some(bytes))?;
    Ok(Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_password_and_binds_it_to_server() {
        let mut p = Props::new();
        save(
            &mut p,
            &json!({"server":"https://example.org/dav","account":"example","password":"应用密码"}),
        )
        .unwrap();
        assert!(!view(&p).to_string().contains("应用密码"));
        assert_eq!(
            dpapi(&STANDARD.decode(&p["dav.secret"]).unwrap(), false).unwrap(),
            "应用密码".as_bytes()
        );
        save(&mut p, &json!({"server":"https://example.net/dav"})).unwrap();
        assert!(!p.contains_key("dav.secret"));
        assert!(server_url("https://name:pass@example.net").is_err());
    }
}
