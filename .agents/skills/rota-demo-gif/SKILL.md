---
name: rota-demo-gif
description: Record or refresh the Rota README GIF from the current Windows desktop client using a scripted local demo and a compact visual check.
---

From the Rota repository root, run `powershell -NoProfile -ExecutionPolicy RemoteSigned -File .agents/skills/rota-demo-gif/scripts/record.ps1`. It requires the Rust toolchain and FFmpeg on PATH and a Windows session that can launch Rota.

The script uses an isolated workspace and a loopback fixture. It records one run through the GET request, JSON scrolling, and response headers. Open only the printed contact sheet to confirm those states, the current interface, and the phone icon. If the layout changed enough to miss a control, inspect the capture source and adjust the scripted interaction before recording again.

The script prints the validated GIF path in a temporary directory. After the visual check, copy it to `outputs/media/rota-classic-demo.gif` and update the README image reference or alt text if needed. Keep the GIF capture and visual check separate from any requested commit or push.
