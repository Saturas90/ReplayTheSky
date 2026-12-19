const { writeFileSync } = process.getBuiltinModule('node:fs')
const { syncBuiltinESMExports } = process.getBuiltinModule('node:module')
const net = process.getBuiltinModule('node:net')
const dns = process.getBuiltinModule('node:dns')
const udp = process.getBuiltinModule('node:dgram').Socket.prototype

// Record before throwing so a caller cannot hide a request by catching the error.
function deny() {
  writeFileSync(process.env.PROBE_NETWORK_MARKER, 'attempted')
  throw new Error('Network disabled for the offline probe')
}

net.connect = net.Socket.prototype.connect = deny
net.createConnection = function (target) {
  // tsx looks for its parent's local IPC pipe even under node --import.
  // Deny the pipe too, but do not count it as a network connection.
  const localPrefix = process.platform === 'win32' ? '\\\\?\\pipe\\' : '/'
  if (typeof target === 'string' && target.startsWith(localPrefix)) throw new Error('IPC disabled')
  return deny()
}
process.getBuiltinModule('node:tls').connect = deny
udp.connect = udp.send = udp.sendto = deny
for (const api of [process.getBuiltinModule('node:http'), process.getBuiltinModule('node:https')]) {
  api.get = api.request = deny
}
process.getBuiltinModule('node:http2').connect = deny
for (const api of [dns, dns.promises, dns.Resolver.prototype, dns.promises.Resolver.prototype]) {
  for (const key of Object.getOwnPropertyNames(api)) {
    if (/^(lookup|resolve|reverse)/.test(key)) api[key] = deny
  }
}
globalThis.fetch = globalThis.WebSocket = deny
syncBuiltinESMExports()
