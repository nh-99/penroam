#!/usr/bin/env bash
set -euo pipefail

xvfb-run --auto-servernum pnpm run tauri dev
