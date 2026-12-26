import 'dart:io';

/// Checks whether a host literal or IP address falls in Tailscale's address
/// space (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`, or `*.ts.net`).
///
/// Brackets, a trailing dot and an IPv6 zone id are accepted. The bare
/// `ts.net` apex is not a host.
bool isTailnetHost(String rawHost) {
  var host = rawHost.trim().toLowerCase();
  if (host.startsWith('[') && host.endsWith(']') && host.length > 2) {
    host = host.substring(1, host.length - 1);
  }
  if (host.endsWith('.')) host = host.substring(0, host.length - 1);
  if (host.isEmpty) return false;
  if (host.endsWith('.ts.net') &&
      host.length > '.ts.net'.length &&
      !host.startsWith('.') &&
      !host.contains('..')) {
    return true;
  }
  final addr = InternetAddress.tryParse(host.split('%').first);
  if (addr == null) return false;
  final bytes = addr.rawAddress;
  if (addr.type == InternetAddressType.IPv4 && bytes.length == 4) {
    return _isTailnetV4(bytes);
  }
  if (addr.type == InternetAddressType.IPv6 && bytes.length == 16) {
    // IPv4-mapped IPv6, e.g. `::ffff:100.64.0.10`.
    if (bytes[0] == 0 &&
        bytes[1] == 0 &&
        bytes[2] == 0 &&
        bytes[3] == 0 &&
        bytes[4] == 0 &&
        bytes[5] == 0 &&
        bytes[6] == 0 &&
        bytes[7] == 0 &&
        bytes[8] == 0 &&
        bytes[9] == 0 &&
        bytes[10] == 0xff &&
        bytes[11] == 0xff) {
      return _isTailnetV4(bytes.sublist(12));
    }
    // fd7a:115c:a1e0::/48
    return bytes[0] == 0xfd &&
        bytes[1] == 0x7a &&
        bytes[2] == 0x11 &&
        bytes[3] == 0x5c &&
        bytes[4] == 0xa1 &&
        bytes[5] == 0xe0;
  }
  return false;
}

bool _isTailnetV4(List<int> bytes) {
  // 100.64.0.0/10 -> first octet 100, top 2 bits of second octet == 01 (64..127).
  return bytes[0] == 100 && (bytes[1] & 0xC0) == 64;
}
