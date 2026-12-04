import pathlib

p = pathlib.Path("crates/mimlys/src/daemon/socket.rs")
s = p.read_text()
old = "    is_peer_gone(error) || error.raw_os_error() == Some(rustix::io::Errno::NOTCONN.raw_os_error())\n"
assert s.count(old) == 1
p.write_text(s.replace(old, "    is_peer_gone(error)\n"))
print("mutated")
