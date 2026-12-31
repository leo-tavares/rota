# Initial AI benchmark reference

December 31, 2026. Codex CLI 0.180.0 on Windows. Each case/profile has one observation at low reasoning effort.

| Case | Profile | Input | Cached input | Output | Total | Seconds | Result |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| Response preview | Luna, reference | 25,575 | 12,707 | 143 | 25,718 | 7.75 | Answer failed |
| Response preview | Luna, refactored | 24,976 | 12,397 | 164 | 25,140 | 7.20 | Answer failed |
| Response preview | Sol, refactored | 59,318 | 44,187 | 210 | 59,528 | 11.56 | Answer failed |
| Bulk paste | Luna, reference | 25,470 | 19,949 | 146 | 25,616 | 7.50 | Patch check failed |
| Bulk paste | Luna, refactored | 24,836 | 19,639 | 127 | 24,963 | 6.39 | Patch check failed |
| Bulk paste | Sol, refactored | 73,525 | 67,588 | 229 | 73,754 | 13.32 | Patch check failed |

Reasoning tokens were zero in all six records. Both refactored models failed the receive function, decompress function, and test name checks in the response preview case. Refactored Luna also failed the byte limit and mode checks. All three bulk paste runs failed at the patch scope or presence check, before the regression test ran. Treat the measurements as diagnostics. Savings for completed maintenance tasks remain unverified.

The reference commit was `b9aa87d7b239457c816a331b7c4e4e6c4df8e832` with snapshot `e7b7555c4a219babed58803c4794e584e5dd05df9dc39ff1dfa5b1157684e1be`. The refactored runs used worktree snapshot `bebf15b166deeeb1f657d8cced1c311e6ba49019ba64aecb93ea022d7b597c0f`.

Repository instructions went from 3,187 to 1,793 UTF-8 bytes, a 44% reduction by file size. Track this separately from live token use.
