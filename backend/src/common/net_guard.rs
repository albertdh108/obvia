/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

//! The guard against server-side request forgery (SSRF) for requests the
//! server makes to an address a user typed: webhooks (`obvia-integrations`)
//! and the Odoo import (`obvia-migration`). Only `https://` to a public
//! unicast address, unless the operator allows local targets for
//! development; the address is resolved once and pinned, so a second DNS
//! answer cannot point elsewhere.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Whether an outgoing request (webhook, Odoo import) may not connect to
/// this address (SSRF): anything that
/// is not a public unicast address.
pub fn forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => forbidden_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return forbidden_v4(v4);
            }
            let s = v6.segments();
            // NAT64 (64:ff9b::/96) embeds an IPv4 address.
            if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
                let o = v6.octets();
                return forbidden_v4(Ipv4Addr::new(o[12], o[13], o[14], o[15]));
            }
            // Tunnels that reach IPv4 or local NAT64 networks: 6to4
            // (2002::/16), Teredo (2001::/32), local-use NAT64
            // (64:ff9b:1::/48). None is a target of an outgoing request.
            if s[0] == 0x2002
                || (s[0] == 0x2001 && s[1] == 0)
                || (s[0] == 0x64 && s[1] == 0xff9b && s[2] == 1)
            {
                return true;
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local, fc00::/7
                || (s[0] & 0xffc0) == 0xfe80 // link-local, fe80::/10
                || (s[0] & 0xffc0) == 0xfec0 // site-local (deprecated)
                || (s[0] == 0x2001 && s[1] == 0x0db8) // documentation
                || (s[0] == 0x0100 && s[1..4] == [0, 0, 0]) // discard-only
                || s[0..6] == [0, 0, 0, 0, 0, 0] // IPv4-compatible
        }
    }
}

fn forbidden_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local() // 169.254.0.0/16, cloud metadata
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || o[0] == 0 // this network
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // shared address space, CGNAT
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // IETF protocol assignments
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // benchmarking
        || o[0] >= 240 // reserved
}

/// Why a URL is refused before anything is sent.
#[derive(Debug, PartialEq)]
pub enum UrlProblem {
    Malformed,
    /// Not `https://` (`http://` only when local targets are allowed).
    Scheme,
    /// A user name or password in the URL.
    Credentials,
}

/// The host and port of an outgoing URL, checked as far as can be without
/// resolving it.
pub fn check_url(url: &str, allow_local: bool) -> Result<(reqwest::Url, String, u16), UrlProblem> {
    let parsed = reqwest::Url::parse(url).map_err(|_| UrlProblem::Malformed)?;
    match parsed.scheme() {
        "https" => {}
        "http" if allow_local => {}
        _ => return Err(UrlProblem::Scheme),
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UrlProblem::Credentials);
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or(UrlProblem::Malformed)?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let port = parsed
        .port_or_known_default()
        .ok_or(UrlProblem::Malformed)?;
    Ok((parsed, host, port))
}

/// The address to connect to: the first of the host's addresses, when
/// none of them is forbidden.
pub async fn resolve_target(
    host: &str,
    port: u16,
    allow_local: bool,
) -> Result<SocketAddr, String> {
    let addrs: Vec<SocketAddr> = match host.parse::<IpAddr>() {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => tokio::net::lookup_host((host, port))
            .await
            .map_err(|e| format!("host not resolved: {e}"))?
            .collect(),
    };
    let first = *addrs.first().ok_or("host has no address")?;
    if !allow_local && let Some(bad) = addrs.iter().find(|a| forbidden_ip(a.ip())) {
        return Err(format!(
            "refused: {} resolves to a non-public address ({})",
            host,
            bad.ip()
        ));
    }
    Ok(first)
}
