# Knoxframe security policy

Knoxframe is a local prototype. It does not authenticate players. Keep tests isolated, bind to `127.0.0.1` and use a fresh profile with disposable credentials. Don't forward ports or use a world you care about.

Raw captures can include passwords and private game data. Keep captures, extracted startup files and saves under `local/`. Never attach them to public issues or pull requests.

## Report a security issue

1. Open the [Security tab](https://github.com/xhthc/Knoxframe/security). If **Report a vulnerability** is available, submit a private report there.
2. If the button is missing, [open an issue](https://github.com/xhthc/Knoxframe/issues) asking for a private contact. Leave out the affected component, reproduction steps, logs and any sensitive details.
3. In private, include the Knoxframe commit, client version, operating system, impact and the smallest example that reproduces the problem. Replace personal data with test values.

For ordinary gameplay bugs, see [Contributing](CONTRIBUTING.md).
