use super::*;
use std::net::{IpAddr, Ipv4Addr};

pub fn xray_array(items: &[serde_json::Value]) -> Result<Vec<Node>, String> {
    let is_proxy_outbound = |v: &serde_json::Value| {
        matches!(
            v["protocol"].as_str(),
            Some("vless" | "hysteria" | "hysteria2" | "shadowsocks" | "trojan" | "vmess")
        )
    };
    let mut singles = Vec::new();
    let mut multis = Vec::new();
    for item in items {
        let Some(outbounds) = item["outbounds"].as_array() else {
            continue;
        };
        let count = outbounds.iter().filter(|v| is_proxy_outbound(v)).count();
        if count == 1 {
            singles.push(item);
        } else if count > 1 {
            multis.push(item);
        }
    }
    let mut seen = HashSet::new();
    let mut nodes = Vec::new();
    let mut push_unique = |batch: Vec<Node>| -> bool {
        for n in batch {
            let mut key_proxy = n.proxy.clone();
            key_proxy.remove(Value::from("name"));
            let sig = serde_json::to_string(&key_proxy).unwrap_or_default();
            if seen.insert(sig) {
                nodes.push(n);
                if nodes.len() >= 2000 {
                    return true;
                }
            }
        }
        false
    };
    for item in singles {
        if let Ok(batch) = xray_config(item, true) {
            if push_unique(batch) {
                break;
            }
        }
    }
    for item in multis {
        if let Ok(batch) = xray_config(item, true) {
            if push_unique(batch) {
                break;
            }
        }
    }
    if nodes.is_empty() {
        return Err("В массиве Xray JSON нет совместимых серверов".into());
    }
    finish(nodes)
}

pub fn xray_vless(value: &serde_json::Value) -> Result<Vec<Node>, String> {
    xray_config(value, false)
}

fn xray_config(value: &serde_json::Value, lenient: bool) -> Result<Vec<Node>, String> {
    let error = "В Xray JSON нет совместимого исходящего подключения";
    let outbounds = value["outbounds"].as_array().ok_or(error)?;
    let remarks = value["remarks"].as_str().map(str::trim).unwrap_or("");
    let proxy_entries: Vec<&serde_json::Value> = outbounds
        .iter()
        .filter(|v| {
            matches!(
                v["protocol"].as_str(),
                Some("vless" | "hysteria" | "hysteria2" | "shadowsocks" | "trojan" | "vmess")
            )
        })
        .collect();
    let single_proxy = proxy_entries.len() == 1;
    let pick_name = |tag: &str, fallback: &str| -> String {
        if !remarks.is_empty() {
            if single_proxy
                || tag.is_empty()
                || tag.eq_ignore_ascii_case("proxy")
                || tag.to_ascii_lowercase().contains("-wl-")
            {
                return remarks.to_owned();
            }
            return format!("{remarks} · {tag}");
        }
        if !tag.is_empty() {
            tag.to_owned()
        } else {
            fallback.to_owned()
        }
    };

    let description = [
        value["meta"]["serverDescription"].as_str(),
        value["description"].as_str(),
        value["note"].as_str(),
        value["comment"].as_str(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .find(|s| !s.is_empty() && *s != remarks)
    .map(str::to_owned);
    let mut result = Vec::new();
    for outbound in proxy_entries {
        let proto = outbound["protocol"].as_str().unwrap_or("");
        let tag = outbound["tag"].as_str().unwrap_or("");
        let parsed = match proto {
            "vless" => parse_xray_vless_outbound(outbound, tag, &pick_name),
            "hysteria" | "hysteria2" => parse_xray_hysteria2_outbound(outbound, tag, &pick_name),
            "shadowsocks" => parse_xray_ss_outbound(outbound, tag, &pick_name),
            "trojan" => parse_xray_trojan_outbound(outbound, tag, &pick_name),
            "vmess" => parse_xray_vmess_outbound(outbound, tag, &pick_name),
            _ => continue,
        };
        match parsed {
            Ok(batch) => {
                for mut n in batch {
                    if n.description.is_none() {
                        n.description = description.clone();
                    }
                    result.push(n);
                    if result.len() > 2000 {
                        return Err("Лимит — 2000 серверов".into());
                    }
                }
            }
            Err(err) => {
                if !lenient {
                    return Err(err);
                }
            }
        }
    }
    if result.is_empty() {
        return Err(error.into());
    }
    finish(result)
}

fn parse_xray_vless_outbound(
    outbound: &serde_json::Value,
    tag: &str,
    pick_name: &dyn Fn(&str, &str) -> String,
) -> Result<Vec<Node>, String> {
    let error = "В Xray JSON нет совместимого исходящего подключения VLESS";
    let stream = &outbound["streamSettings"];
    let network = match stream["network"].as_str().unwrap_or("tcp") {
        "tcp" | "raw" => "tcp",
        "ws" => "ws",
        "grpc" => "grpc",
        "xhttp" => "xhttp",
        _ => return Err("Транспорт VLESS из Xray JSON не поддерживается".into()),
    };
    if [
        &stream["tcpSettings"]["header"],
        &stream["rawSettings"]["header"],
    ]
    .iter()
    .any(|header| header["type"].as_str().is_some_and(|kind| kind != "none"))
    {
        return Err("Маскировка TCP из Xray JSON не поддерживается".into());
    }
    let security = stream["security"].as_str().unwrap_or("none");
    let tls = &stream[format!("{security}Settings")];
    if tls["allowInsecure"].as_bool() == Some(true) {
        return Err("Импорт VLESS требует проверки TLS-сертификата".into());
    }
    let mut nodes = Vec::new();
    for peer in outbound["settings"]["vnext"].as_array().ok_or(error)? {
        let address = peer["address"].as_str().ok_or(error)?;
        let port = peer["port"]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0)
            .ok_or(error)?;
        for user in peer["users"].as_array().ok_or(error)? {
            let id = user["id"].as_str().ok_or(error)?;
            uuid::Uuid::parse_str(id).map_err(|_| error)?;
            let name = pick_name(tag, &format!("VLESS · {address}"));
            let mut proxy = serde_json::json!({
                "type": "vless",
                "server": address,
                "port": port,
                "uuid": id,
                "network": network,
                "udp": true
            });
            if let Some(flow) = user["flow"].as_str().filter(|v| !v.is_empty()) {
                proxy["flow"] = serde_json::json!(flow);
            }
            if security != "none" {
                proxy["tls"] = serde_json::json!(true);
                if let Some(sni) = tls["serverName"].as_str().filter(|v| !v.is_empty()) {
                    proxy["servername"] = serde_json::json!(sni);
                }
                if let Some(fp) = tls["fingerprint"].as_str().filter(|v| !v.is_empty()) {
                    proxy["client-fingerprint"] = serde_json::json!(fp);
                }
                if let Some(alpn) = tls["alpn"].as_array() {
                    let list: Vec<&str> = alpn.iter().filter_map(|v| v.as_str()).collect();
                    if !list.is_empty() {
                        proxy["alpn"] = serde_json::json!(list);
                    }
                }
            }
            if security == "reality" {
                let pbk = tls["publicKey"]
                    .as_str()
                    .or_else(|| tls["password"].as_str())
                    .filter(|v| !v.is_empty())
                    .ok_or(error)?;
                let sid = tls["shortId"].as_str().unwrap_or("");
                proxy["reality-opts"] = serde_json::json!({
                    "public-key": pbk,
                    "short-id": sid
                });
            }
            if network == "ws" {
                let ws = &stream["wsSettings"];
                let mut opts = serde_json::Map::new();
                opts.insert(
                    "path".into(),
                    serde_json::json!(ws["path"].as_str().unwrap_or("/")),
                );
                if let Some(host) = ws["host"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .or_else(|| ws["headers"]["Host"].as_str().filter(|v| !v.is_empty()))
                {
                    opts.insert("headers".into(), serde_json::json!({ "Host": host }));
                }
                proxy["ws-opts"] = opts.into();
            } else if network == "grpc" {
                if stream["grpcSettings"]["multiMode"] == true {
                    return Err("Режим gRPC multiMode не поддерживается".into());
                }
                if let Some(service) = stream["grpcSettings"]["serviceName"].as_str() {
                    proxy["grpc-opts"] = serde_json::json!({ "grpc-service-name": service });
                }
            } else if network == "xhttp" {
                let xhttp = &stream["xhttpSettings"];
                let mut opts = serde_json::Map::new();
                let path = xhttp["path"].as_str().filter(|v| !v.is_empty()).unwrap_or("/");
                opts.insert("path".into(), serde_json::json!(path));
                if let Some(host) = xhttp["host"].as_str().filter(|v| !v.is_empty()) {
                    opts.insert("host".into(), serde_json::json!(host));
                }
                if let Some(mode) = xhttp["mode"].as_str().filter(|v| !v.is_empty()) {
                    opts.insert("mode".into(), serde_json::json!(mode));
                }
                proxy["xhttp-opts"] = opts.into();
            }
            nodes.extend(node(&name, proxy)?);
        }
    }
    Ok(nodes)
}

fn parse_xray_hysteria2_outbound(
    outbound: &serde_json::Value,
    tag: &str,
    pick_name: &dyn Fn(&str, &str) -> String,
) -> Result<Vec<Node>, String> {
    let error = "Некорректный узел Hysteria2 в Xray JSON";
    let settings = &outbound["settings"];
    let stream = &outbound["streamSettings"];
    let hy = &stream["hysteriaSettings"];
    let version = settings["version"]
        .as_u64()
        .or_else(|| hy["version"].as_u64())
        .unwrap_or(2);
    if version != 2 {
        return Err(error.into());
    }
    let address = settings["address"].as_str().filter(|v| !v.is_empty()).ok_or(error)?;
    let port = settings["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .filter(|p| *p != 0)
        .ok_or(error)?;
    let auth = hy["auth"]
        .as_str()
        .or_else(|| settings["auth"].as_str())
        .unwrap_or("");
    let tls = &stream["tlsSettings"];
    let sni = tls["serverName"].as_str().filter(|v| !v.is_empty()).unwrap_or(address);
    let mut proxy = serde_json::json!({
        "type": "hysteria2",
        "server": address,
        "port": port,
        "password": auth,
        "sni": sni
    });
    if let Some(alpn) = tls["alpn"].as_array() {
        let list: Vec<&str> = alpn.iter().filter_map(|v| v.as_str()).collect();
        if !list.is_empty() {
            proxy["alpn"] = serde_json::json!(list);
        }
    }
    let name = pick_name(tag, &format!("HY2 · {address}"));
    node(&name, proxy)
}

fn parse_xray_ss_outbound(
    outbound: &serde_json::Value,
    tag: &str,
    pick_name: &dyn Fn(&str, &str) -> String,
) -> Result<Vec<Node>, String> {
    let error = "Некорректный узел Shadowsocks в Xray JSON";
    let servers = outbound["settings"]["servers"].as_array().ok_or(error)?;
    let mut nodes = Vec::new();
    for srv in servers {
        let address = srv["address"].as_str().filter(|v| !v.is_empty()).ok_or(error)?;
        let port = srv["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .ok_or(error)?;
        let method = srv["method"].as_str().filter(|v| !v.is_empty()).ok_or(error)?;
        let password = srv["password"].as_str().unwrap_or("");
        let proxy = serde_json::json!({
            "type": "ss",
            "server": address,
            "port": port,
            "cipher": method,
            "password": password,
            "udp": true
        });
        let name = pick_name(tag, &format!("SS · {address}"));
        nodes.extend(node(&name, proxy)?);
    }
    Ok(nodes)
}

fn parse_xray_trojan_outbound(
    outbound: &serde_json::Value,
    tag: &str,
    pick_name: &dyn Fn(&str, &str) -> String,
) -> Result<Vec<Node>, String> {
    let error = "Некорректный узел Trojan в Xray JSON";
    let servers = outbound["settings"]["servers"].as_array().ok_or(error)?;
    let tls = &outbound["streamSettings"]["tlsSettings"];
    let mut nodes = Vec::new();
    for srv in servers {
        let address = srv["address"].as_str().filter(|v| !v.is_empty()).ok_or(error)?;
        let port = srv["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .ok_or(error)?;
        let password = srv["password"].as_str().filter(|v| !v.is_empty()).ok_or(error)?;
        let sni = tls["serverName"].as_str().filter(|v| !v.is_empty()).unwrap_or(address);
        let proxy = serde_json::json!({
            "type": "trojan",
            "server": address,
            "port": port,
            "password": password,
            "sni": sni,
            "udp": true
        });
        let name = pick_name(tag, &format!("Trojan · {address}"));
        nodes.extend(node(&name, proxy)?);
    }
    Ok(nodes)
}

fn parse_xray_vmess_outbound(
    outbound: &serde_json::Value,
    tag: &str,
    pick_name: &dyn Fn(&str, &str) -> String,
) -> Result<Vec<Node>, String> {
    let error = "Некорректный узел VMess в Xray JSON";
    let peers = outbound["settings"]["vnext"].as_array().ok_or(error)?;
    let stream = &outbound["streamSettings"];
    let network = stream["network"].as_str().unwrap_or("tcp");
    let security = stream["security"].as_str().unwrap_or("none");
    let tls = &stream["tlsSettings"];
    let mut nodes = Vec::new();
    for peer in peers {
        let address = peer["address"].as_str().filter(|v| !v.is_empty()).ok_or(error)?;
        let port = peer["port"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .filter(|p| *p != 0)
            .ok_or(error)?;
        for user in peer["users"].as_array().ok_or(error)? {
            let id = user["id"].as_str().ok_or(error)?;
            uuid::Uuid::parse_str(id).map_err(|_| error)?;
            let alter_id = user["alterId"].as_u64().unwrap_or(0);
            let cipher = user["security"].as_str().unwrap_or("auto");
            let mut proxy = serde_json::json!({
                "type": "vmess",
                "server": address,
                "port": port,
                "uuid": id,
                "alterId": alter_id,
                "cipher": cipher,
                "udp": true
            });
            if security == "tls" {
                proxy["tls"] = serde_json::json!(true);
                if let Some(sni) = tls["serverName"].as_str().filter(|v| !v.is_empty()) {
                    proxy["servername"] = serde_json::json!(sni);
                }
            }
            if network == "ws" {
                let ws = &stream["wsSettings"];
                let mut opts = serde_json::Map::new();
                opts.insert(
                    "path".into(),
                    serde_json::json!(ws["path"].as_str().unwrap_or("/")),
                );
                if let Some(host) = ws["host"]
                    .as_str()
                    .filter(|v| !v.is_empty())
                    .or_else(|| ws["headers"]["Host"].as_str().filter(|v| !v.is_empty()))
                {
                    opts.insert("headers".into(), serde_json::json!({ "Host": host }));
                }
                proxy["network"] = serde_json::json!("ws");
                proxy["ws-opts"] = opts.into();
            }
            let name = pick_name(tag, &format!("VMess · {address}"));
            nodes.extend(node(&name, proxy)?);
        }
    }
    Ok(nodes)
}

pub const LAN_PORT: u16 = 18992;
pub const LAN_CIPHER: &str = "chacha20-ietf-poly1305";

fn node(name: &str, proxy: serde_json::Value) -> Result<Vec<Node>, String> {
    let proxy = serde_yaml::to_value(proxy).map_err(|_| "Некорректная конфигурация")?;
    let proxy = proxy
        .as_mapping()
        .cloned()
        .ok_or("Некорректная конфигурация")?;
    Ok(vec![Node {
        name: name.into(),
        enabled: true,
        proxy,
        description: None,
        dialer_proxy: None,
        final_mask: None,
        spider_x: None,
        delay: None,
        quality: NodeQuality::default(),
        subscription_ids: Vec::new(),
        manually_added: true,
    }])
}

pub fn lan_node(input: &str) -> Result<Vec<Node>, String> {
    let error = "Нужна ссылка LAN-хоста Everty с частным IPv4 и ключом";
    let url = Url::parse(input).map_err(|_| error)?;
    let ip: Ipv4Addr = url.host_str().ok_or(error)?.parse().map_err(|_| error)?;
    let key = url.username();
    if !ip.is_private()
        || url.port() != Some(LAN_PORT)
        || key.len() != 32
        || !key.bytes().all(|b| b.is_ascii_hexdigit())
        || url.password().is_some()
        || !url.path().is_empty()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(error.into());
    }
    node(
        &format!("LAN · {ip}"),
        serde_json::json!({
            "type":"ss", "server":ip, "port":LAN_PORT, "cipher":LAN_CIPHER,
            "password":key, "udp":true
        }),
    )
}

pub fn is_lan_node(node: &Node) -> bool {
    node.proxy.get("type").and_then(Value::as_str) == Some("ss")
}

pub fn amnezia_conf(input: &str) -> Result<Vec<Node>, String> {
    let mut sections =
        std::collections::BTreeMap::<_, std::collections::BTreeMap<String, &str>>::new();
    let mut section = "";
    let error = "Некорректный .conf WireGuard/AmneziaWG. Нужен один [Interface] и один [Peer]";
    for line in input.lines() {
        let line = line.split(['#', ';']).next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        match line {
            "[Interface]" | "[Peer]" => {
                if sections.insert(line, Default::default()).is_some() {
                    return Err(error.into());
                }
                section = line;
            }
            _ => {
                let (key, value) = line.split_once('=').ok_or(error)?;
                if sections
                    .get_mut(section)
                    .ok_or(error)?
                    .insert(key.trim().to_ascii_lowercase(), value.trim())
                    .is_some()
                {
                    return Err(error.into());
                }
            }
        }
    }
    let interface = sections.get("[Interface]").ok_or(error)?;
    let peer = sections.get("[Peer]").ok_or(error)?;
    let key = |value: Option<&&str>| -> Result<String, String> {
        let value = *value.ok_or(error)?;
        if general_purpose::STANDARD
            .decode(value)
            .is_ok_and(|decoded| decoded.len() == 32)
        {
            Ok(value.into())
        } else {
            Err("В .conf указан некорректный ключ WireGuard".into())
        }
    };
    let (server, port) = peer
        .get("endpoint")
        .ok_or(error)?
        .rsplit_once(':')
        .ok_or(error)?;
    let server = server.trim_start_matches('[').trim_end_matches(']');
    let port = port.parse::<u16>().ok().filter(|p| *p != 0).ok_or(error)?;
    if url::Host::parse(server).is_err() && server.parse::<IpAddr>().is_err() {
        return Err(error.into());
    }
    let allowed: Vec<_> = peer
        .get("allowedips")
        .ok_or(error)?
        .split(',')
        .map(str::trim)
        .collect();
    if allowed.iter().any(|ip| ip.parse::<ipnet::IpNet>().is_err()) {
        return Err(error.into());
    }
    let mut proxy = serde_json::json!({
        "type":"wireguard", "server":server, "port":port, "udp":true,
        "private-key":key(interface.get("privatekey"))?, "public-key":key(peer.get("publickey"))?,
        "allowed-ips":allowed
    });
    for addr in interface.get("address").ok_or(error)?.split(',') {
        let net = addr.trim().parse::<ipnet::IpNet>().map_err(|_| error)?;
        let field = if net.addr().is_ipv4() { "ip" } else { "ipv6" };
        if !proxy[field].is_null() {
            return Err(error.into());
        }
        proxy[field] = serde_json::json!(net.addr());
    }
    if let Some(psk) = peer.get("presharedkey") {
        proxy["pre-shared-key"] = serde_json::json!(key(Some(psk))?);
    }
    if let Some(mtu) = interface.get("mtu") {
        proxy["mtu"] = serde_json::json!(mtu.parse::<u16>().map_err(|_| error)?);
    }
    if let Some(dns) = interface.get("dns") {
        let servers: Vec<IpAddr> = dns
            .split(',')
            .map(|ip| ip.trim().parse())
            .collect::<Result<_, _>>()
            .map_err(|_| error)?;
        proxy["dns"] = serde_json::json!(servers);
        proxy["remote-dns-resolve"] = serde_json::json!(true);
    }
    if let Some(value) = peer.get("persistentkeepalive") {
        if !value.eq_ignore_ascii_case("off") {
            let (low, high) = value.split_once('-').unwrap_or((value, value));
            let low = low.trim().parse::<u16>().map_err(|_| error)?;
            let high = high.trim().parse::<u16>().map_err(|_| error)?;
            if low > high {
                return Err(error.into());
            }
            proxy["persistent-keepalive"] = serde_json::json!(low + (high - low) / 2);
        }
    }
    let mut options = serde_json::Map::new();
    for (name, value) in interface {
        let number = matches!(
            name.as_str(),
            "jc" | "jmin" | "jmax" | "s1" | "s2" | "s3" | "s4" | "itime"
        );
        let field = match name.as_str() {
            "headerprotectionkey" => "header-protection-key",
            "contentpaddingaddition" => "content-padding-addition",
            "rekeyaftertime" => "rekey-after-time",
            "rekeytimeout" => "rekey-timeout",
            "rejectaftertime" => "reject-after-time",
            "keepalivetimeout" => "keepalive-timeout",
            "maxhandshakeattempts" => "max-handshake-attempts",
            "randomtrailers" => "random-trailers",
            "disablecookies" => "disable-cookies",
            "h1" | "h2" | "h3" | "h4" | "i1" | "i2" | "i3" | "i4" | "i5" | "j1" | "j2" | "j3" => {
                name
            }
            _ if number => name,
            "address" | "dns" | "privatekey" | "mtu" | "listenport" => continue,
            _ => return Err("В .conf есть неподдерживаемые параметры интерфейса".into()),
        };
        let value = if number {
            serde_json::json!(value.parse::<u32>().map_err(|_| error)?)
        } else if matches!(field, "random-trailers" | "disable-cookies") {
            serde_json::json!(match *value {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => return Err(error.into()),
            })
        } else {
            serde_json::json!(value)
        };
        options.insert(field.into(), value);
    }
    if peer.keys().any(|key| {
        !matches!(
            key.as_str(),
            "endpoint" | "publickey" | "presharedkey" | "allowedips" | "persistentkeepalive"
        )
    }) {
        return Err("В .conf есть неподдерживаемые параметры пира".into());
    }
    let is_awg = !options.is_empty();
    if is_awg {
        if options.keys().any(|field| field.contains('-')) {
            options.insert("version".into(), serde_json::json!(3));
        }
        proxy["amnezia-wg-option"] = options.into();
    }
    node(
        &format!(
            "{} · {server}",
            if is_awg { "AmneziaWG" } else { "WireGuard" }
        ),
        proxy,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_pairing_restricts_address_and_credentials() {
        let key = "0123456789abcdef0123456789abcdef";
        let link = |ip| format!("everty-lan://{key}@{ip}:{LAN_PORT}");
        let nodes = parse_subscription(&link("192.168.1.9")).unwrap();
        assert!(is_lan_node(&nodes[0]));
        assert!(parse_subscription(&link("203.0.113.9")).is_err());
        assert!(parse_subscription(&link("127.0.0.1")).is_err());
        assert!(parse_subscription(&format!("{}?key=no", link("10.0.0.9"))).is_err());
    }

    #[test]
    fn xray_client_outbound_keeps_vless_transport_and_tls() {
        let node = parse_subscription(
            r#"{
            "outbounds":[{"protocol":"vless","tag":"Xray","settings":{"vnext":[
              {"address":"example.invalid","port":443,"users":[
                {"id":"00000000-0000-4000-8000-000000000001","encryption":"none"}]}]},
              "streamSettings":{"network":"ws","security":"tls",
              "tlsSettings":{"serverName":"example.invalid"},"wsSettings":{"path":"/vpn"}}}]
        }"#,
        )
        .unwrap()
        .remove(0);
        assert_eq!(node.proxy["type"], "vless");
        assert_eq!(node.proxy["ws-opts"]["path"], "/vpn");
        assert_eq!(node.proxy["servername"], "example.invalid");
    }

    #[test]
    fn awg_config_preserves_v3_fields_and_imports_one_peer() {
        let key = general_purpose::STANDARD.encode([5; 32]);
        let input = format!("[Interface]\nAddress=10.0.0.2/32\nPrivateKey={key}\nHeaderProtectionKey={key}\nRekeyAfterTime=100-120\n\n[Peer]\nPublicKey={key}\nAllowedIPs=0.0.0.0/0\nEndpoint=peer.invalid:443\nPersistentKeepalive=20-30\n");
        let nodes = parse_subscription(&input).unwrap();
        let proxy = &nodes[0].proxy;
        assert_eq!(proxy["amnezia-wg-option"]["version"], 3);
        assert_eq!(proxy["amnezia-wg-option"]["rekey-after-time"], "100-120");
        assert_eq!(proxy["persistent-keepalive"], 25);
        assert!(parse_subscription(&format!("{input}[Peer]\n")).is_err());
    }
}
