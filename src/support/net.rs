use std::net::IpAddr;

/// Strip IPv6 brackets (`[::1]` -> `::1`).
pub fn strip_ipv6_brackets(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host)
}

/// True for localhost, `.local`, `.internal`, `.lan`, single-label hosts, and any non-public IP literal.
pub fn is_private_or_local_host(host: &str) -> bool {
    let clean = strip_ipv6_brackets(host).trim_end_matches('.');

    if clean == "localhost"
        || clean.ends_with(".localhost")
        || clean.ends_with(".local")
        || clean.ends_with(".internal")
        || clean.ends_with(".lan")
        || !clean.contains('.')
    {
        return true;
    }

    clean.parse::<IpAddr>().is_ok_and(is_non_public_ip)
}

/// True for loopback, private, link-local, carrier-grade NAT, broadcast, documentation, unspecified, and multicast IPs.
pub fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || matches!(v4.octets(), [100, 64..=127, _, _] | [0, _, _, _])
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_non_public_ip(IpAddr::V4(mapped));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}
