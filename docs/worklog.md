# 作業メモ

作業リスト（`docs/README.md`）の項目ごとに、やったこと・詰まったこと・残した課題を書く。新しい項目を上に追加する。
新しいセッションで再開するときはここの一番上を読む。

---

## 1-01 ブート情報の受け渡し（2026-11-29）
- 共有クレート `boot-info/` を作成（`BootInfo` / `FrameBufferInfo` / `MemoryMapInfo` / `MemoryDescriptor`）。設計は decisions.md。
- ローダ: `handoff.rs` を追加し、main からブート情報を作ってカーネルに渡すようにした（loader-changes.md #2〜#5）。
- カーネル: ブート情報を受け取り、stride を使って画面全体を紺色で塗る。QEMU で確認済み。
- `run.sh test [秒]` を追加: 画面なしで QEMU を動かし `out/screen.png` と `out/serial.log` を保存する（Claude の自動確認用）。
  ローダがメモリマップをファイルに書くのに時間がかかるので、カーネルまで見るには 15 秒ほど待つ。
- `QEMU_RES=1366x768` で QEMU の解像度を指定できるようにした。ただし QEMU では stride = 幅（1366）になり、
  **実機の stride 1376 は再現できない。** stride の扱いは 12/1 の実機確認項目。
- 残した課題: メモリマップの中身は未確認（1-02 でシリアルに出して確認する）。カーネルのスタックは UEFI のまま。

## 1-02 シリアル出力（2026-11-29）
- `kernel/src/port.rs`（in/out 命令）と `kernel/src/serial.rs`（COM1, 115200 8N1, `serial_print!` / `serial_println!`）を追加。依存に `spin` 0.9（Mutex）。
- 初期化時にループバック試験をして、COM1 がなければ出力を捨てる（実機に COM1 がなくても固まらない）。送信待ちにも回数上限。
- カーネル起動時にフレームバッファ情報とメモリマップをシリアルに出す。QEMU で 102 件・使用可能 120 MiB を確認（1-01 の残課題を解消）。
- 残した課題: 割り込みハンドラから出力するようになったら、ロック中の割り込みでデッドロックしないよう `_print` で割り込みを止める（3-01/3-02 で対応）。

## 1-03 panic 表示（2026-11-29）
- `kernel/src/framebuffer.rs`（最小版: グローバルなフレームバッファ情報、`Color`、`fill_rect` / `fill_screen`）を追加。
- `kernel/src/panic.rs`: 割り込み停止 → 二重 panic なら即停止 → シリアルのロックを強制解除してメッセージ → 画面を赤 (176,16,32) → `cli; hlt` で停止。
- `RSOS_PANIC_TEST=1 ./run.sh test 15` で panic を起こすテストができる（`option_env!` なので通常ビルドには入らない）。QEMU で確認済み。
- 残した課題: 画面に文字を出すのは 2-02 のあと。
