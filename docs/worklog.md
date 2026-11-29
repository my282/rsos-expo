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
