# A test authority and a loopback certificate

Used by `tests/tls_roots.rs` only. **Not a real authority, and the key is not a secret:** it signs
nothing but the certificate beside it, which is good for `localhost` and `127.0.0.1`, and the
authority's own key was discarded when they were made.

Made with OpenSSL (an EC P-256 key for each; the authority self-signed, the server's certificate
signed by it), **valid for 40000 days (to July 2136)**, so that no test fails for a date:

- `ca.pem`: the authority (`basicConstraints` CA:TRUE, pathlen 0; `keyUsage` keyCertSign).
- `server.pem`, `server.key`: the server's certificate (CA:FALSE, `serverAuth`, SAN `DNS:localhost`,
  `IP:127.0.0.1`) and its PKCS#8 key.
