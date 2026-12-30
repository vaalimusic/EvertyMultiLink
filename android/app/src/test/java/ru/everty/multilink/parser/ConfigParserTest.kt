package ru.everty.multilink.parser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ConfigParserTest {

    @Test
    fun parsesClashYamlWithVlessAndHysteria2() {
        val yaml = """
            mixed-port: 7890
            proxies:
            - name: 🇩🇪⚡Германия
              type: vless
              server: pbbtctziex.liberty-nodes.online
              port: 8443
              uuid: 337261ba-e7bc-4c81-9442-9580a3da8b3c
              network: tcp
              udp: true
              flow: xtls-rprx-vision
              tls: true
              servername: 0rgo3r7lrr.zoom.us
              client-fingerprint: firefox
              reality-opts:
                public-key: nYrWjkzhBoGSNusIv7c-32q9M3-CmUcZRQT7WKURL0Y
                short-id: 99bc67ffe37b513c
            - name: 🇳🇱🎮Нидерланды GAMING
              type: hysteria2
              server: cxarpwwwwr.liberty-nodes.online
              port: 8449
              password: 337261ba-e7bc-4c81-9442-9580a3da8b3c
              sni: snidp36462.jasontech.online
              alpn:
              - h3
        """.trimIndent()

        val nodes = ConfigParser.parse(yaml)
        assertEquals(2, nodes.size)
        assertEquals("🇩🇪⚡Германия", nodes[0].name)
        assertEquals("vless", nodes[0].outbound?.get("type"))
        assertEquals("reality", nodes[0].security)
        assertEquals("🇳🇱🎮Нидерланды GAMING", nodes[1].name)
        assertEquals("hysteria2", nodes[1].outbound?.get("type"))
        assertEquals(8449, nodes[1].port)
    }

    @Test
    fun parsesXrayJsonArrayWithVlessHysteriaShadowsocksAndXhttp() {
        val json = """
            [
              {
                "remarks": "🇩🇪⚡Германия",
                "outbounds": [
                  {
                    "tag": "proxy",
                    "protocol": "vless",
                    "settings": {
                      "vnext": [{
                        "address": "pbbtctziex.liberty-nodes.online",
                        "port": 8443,
                        "users": [{"id": "337261ba-e7bc-4c81-9442-9580a3da8b3c", "encryption": "none", "flow": "xtls-rprx-vision"}]
                      }]
                    },
                    "streamSettings": {
                      "network": "tcp",
                      "security": "reality",
                      "realitySettings": {
                        "serverName": "0rgo3r7lrr.zoom.us",
                        "publicKey": "nYrWjkzhBoGSNusIv7c-32q9M3-CmUcZRQT7WKURL0Y",
                        "shortId": "99bc67ffe37b513c",
                        "fingerprint": "firefox"
                      }
                    }
                  }
                ]
              },
              {
                "remarks": "🇳🇱🎮Нидерланды GAMING",
                "outbounds": [
                  {
                    "tag": "proxy",
                    "protocol": "hysteria",
                    "settings": {"address": "cxarpwwwwr.liberty-nodes.online", "port": 8449, "version": 2},
                    "streamSettings": {
                      "network": "hysteria",
                      "hysteriaSettings": {"version": 2, "auth": "337261ba-e7bc-4c81-9442-9580a3da8b3c"},
                      "security": "tls",
                      "tlsSettings": {"serverName": "snidp36462.jasontech.online", "alpn": ["h3"]}
                    }
                  }
                ]
              },
              {
                "remarks": "🇮🇹Италия SS",
                "outbounds": [
                  {
                    "tag": "proxy",
                    "protocol": "shadowsocks",
                    "settings": {
                      "servers": [{
                        "address": "npiaxnxquj.liberty-nodes.online",
                        "port": 2030,
                        "password": "secret",
                        "method": "2022-blake3-aes-256-gcm"
                      }]
                    }
                  }
                ]
              },
              {
                "remarks": "🇹🇷⚪Турция (БС-3)☁️",
                "outbounds": [
                  {
                    "tag": "proxy-wl-wrab-live-direct",
                    "protocol": "vless",
                    "settings": {
                      "vnext": [{
                        "address": "wrab.live",
                        "port": 9443,
                        "users": [{"id": "337261ba-e7bc-4c81-9442-9580a3da8b3c", "encryption": "none", "flow": ""}]
                      }]
                    },
                    "streamSettings": {
                      "network": "xhttp",
                      "xhttpSettings": {"mode": "stream-one", "host": "", "path": "/api/v2/stream"},
                      "security": "reality",
                      "realitySettings": {
                        "serverName": "wrab.live",
                        "publicKey": "tGPqiaIg1iOEZUy-UQhyNsOHD5ACi8Wx6NCQ7PmDFHQ",
                        "shortId": "bbc79c335c1985a1",
                        "fingerprint": "firefox"
                      }
                    }
                  }
                ]
              }
            ]
        """.trimIndent()

        val nodes = ConfigParser.parse(json)
        assertEquals(4, nodes.size)
        assertTrue(nodes.any { it.name == "🇩🇪⚡Германия" && it.outbound?.get("type") == "vless" })
        assertTrue(nodes.any { it.name == "🇳🇱🎮Нидерланды GAMING" && it.outbound?.get("type") == "hysteria2" })
        assertTrue(nodes.any { it.name == "🇮🇹Италия SS" && it.outbound?.get("type") == "ss" })
        assertTrue(nodes.any { it.name == "🇹🇷⚪Турция (БС-3)☁️" && it.type == "xhttp" })
    }

    @Test
    fun shareUriPreservesRealityAndHysteria2Fields() {
        val yaml = """
            proxies:
            - name: DE-Reality
              type: vless
              server: example.com
              port: 8443
              uuid: 337261ba-e7bc-4c81-9442-9580a3da8b3c
              network: tcp
              flow: xtls-rprx-vision
              tls: true
              servername: zoom.us
              client-fingerprint: firefox
              reality-opts:
                public-key: TEST_PBK_KEY
                short-id: 99bc67ff
            - name: NL-HY2
              type: hysteria2
              server: hy.example.com
              port: 8449
              password: my-secret-password
              sni: sni.example.com
              alpn:
              - h3
        """.trimIndent()

        val nodes = ConfigParser.parse(yaml)
        val vlessUri = nodes[0].toShareUri()
        assertTrue(vlessUri.startsWith("vless://"))
        assertTrue(vlessUri.contains("pbk=TEST_PBK_KEY"))
        assertTrue(vlessUri.contains("sid=99bc67ff"))
        assertTrue(vlessUri.contains("flow=xtls-rprx-vision"))

        val hy2Uri = nodes[1].toShareUri()
        assertTrue(hy2Uri.startsWith("hysteria2://my-secret-password@hy.example.com:8449"))
        assertTrue(hy2Uri.contains("sni=sni.example.com"))
    }

    @Test
    fun ruleValidatorAdaptivelyImportsDesktopRoutingJson() {
        val desktopJson = """
            {
              "version": 1,
              "policy": "Smart",
              "rules": [
                "DOMAIN-SUFFIX,youtube.com,MULTILINK",
                "PROCESS-NAME,chrome.exe,DIRECT",
                "IP-CIDR,192.168.0.0/16,DIRECT",
                "DOMAIN-SUFFIX,broken domain with spaces,DIRECT"
              ]
            }
        """.trimIndent()

        val res = ru.everty.multilink.core.RuleValidator.importAdaptiveRoutingJson(desktopJson)!!
        assertEquals(2, res.imported.size)
        assertEquals(2, res.skipped.size)
        assertEquals("PROXY", res.imported[0].action)
    }
}
