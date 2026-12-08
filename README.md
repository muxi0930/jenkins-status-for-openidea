# Jenkins Status for OpenIDEA

A sidebar dashboard plugin for [OpenIDEA](https://github.com/l0ng-ai/openidea) that connects to your Jenkins server to monitor job statuses grouped by Jenkins Views, inspect Build Executor Status and Build Queue, and trigger (including parameterized) builds directly inside the IDE.

## Features

- **Project Status & View Grouping**: Displays Jenkins jobs with traffic-light indicators (deploying/pulsing blue, success/green, failed/red, unstable/yellow, disabled/gray). Supports switching Jenkins Views (tags) and collapsible grouping by View under "All".
- **Scoped Auto-Refresh**: Built-in dropdown in the sidebar (`Off`, `5s`, `10s`, `30s`, `1m`, `30m`, `1h`) that only refreshes the currently active tab and selected View.
- **Build Executor Status & Queue**: Dedicated second tab showing real-time node health, busy/idle executors (including Flyweight executors), build progress bars, and queued builds.
- **Parameterized Build & Deploy Confirmation**: Automatically fetches job parameter definitions (`String`, `Text`, `Choice`, `Boolean`, `Password`) and submits them via `/buildWithParameters`. Includes an optional "Confirm before deploy" setting (enabled by default).
- **Secure Credentials**: Stores HTTP Basic Auth (`username:apiToken`) in the OS keychain via OpenIDEA's `secrets` capability.

## Capabilities & Why They Are Needed

This plugin declares the following capabilities in `plugin.toml`:

- `storage` *(required, Low risk)*: Persists local UI state such as the selected Jenkins View, active tab, and auto-refresh interval.
- `net:ask` *(optional, Medium risk)*: Prompts once to allow connecting to an `https://` or `localhost` Jenkins server configured by the user.
- `net:setting:serverUrl` *(optional, Medium risk)*: Allows HTTPS requests to the Jenkins host configured in **Settings › Plugins › Jenkins Status › Jenkins Server URL**.
- `net.http:setting:serverUrl` *(optional, Medium risk)*: Allows plain HTTP requests to intranet Jenkins servers explicitly configured in **Settings › Plugins › Jenkins Status › Jenkins Server URL** and approved by the user.
- `secrets` *(optional, Medium risk)*: Stores the Base64-encoded `username:apiToken` credential in the system keychain and injects it via `{{secret:basic-auth}}` without exposing it to webview JavaScript.

## Development & Build

```bash
# Run unit tests
cargo test

# Build WASM component (wasm32-wasip2) and validate manifest
openidea-plugin build
openidea-plugin check

# Link locally for development in OpenIDEA
openidea-plugin link
```

## License

[Apache-2.0](./LICENSE)
