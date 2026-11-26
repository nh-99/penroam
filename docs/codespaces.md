
## GitHub Codespaces

The repository includes a Codespaces/devcontainer configuration for the Linux desktop build of the Tauri app.

After the container is created, it installs the pinned pnpm and JavaScript dependencies. Run Penroam with:

```bash
bash .devcontainer/run-tauri.sh
```

The equivalent direct command is:

```bash
xvfb-run --auto-servernum pnpm run tauri dev
```

Open the forwarded **Desktop (noVNC)** port to view the application. The first Codespace build downloads the Rust toolchain pinned in `rust-toolchain.toml` when it is needed.
