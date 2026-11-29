# rsos-expo

Rust で書いた x86_64 / UEFI 向けの自作 OS です。学園祭（2026-12-06）での展示用に作っています。

> 🚧 開発中です。展示までに、起動ロゴとデモアニメーションを表示できるところまで作る予定です。

## 誰が書いたか

このリポジトリには、作者が自分で書いたコードと、AI（Claude Code）が生成したコードの両方が入っています。

| 部分 | 書いた人 |
|---|---|
| `loader/`（UEFI ブートローダ）の初期実装: メモリマップ取得、GOP フレームバッファ取得、カーネル ELF のロード、ExitBootServices、カーネルへのジャンプ | 作者（コミット `652e6d1` まで） |
| `run.sh`（ビルド・QEMU 起動・USB 書き込み）、`docs/uefi-reference.md`（UEFI 仕様の要点まとめ） | AI（学習用リポジトリの段階で、作者の依頼により用意） |
| `kernel/` の機能（描画、コンソール、割り込み、デモなど）、展示に向けたローダの追加変更 | AI（Claude Code） |

AI が書いたコミットには `Co-Authored-By: Claude` が付いています。

## ビルドと実行

必要なもの: Rust (stable, rustup), `qemu-system-x86_64`, OVMF, `dosfstools` (`mkfs.fat`), `mtools`

```sh
cp /usr/share/edk2/x64/OVMF_CODE.4m.fd OVMF_CODE_4M.fd   # パスは環境によって異なります
./run.sh
```

## 使っているもの

- フォント: [Noto Sans Mono](https://fonts.google.com/noto/specimen/Noto+Sans+Mono)（SIL Open Font License 1.1）を [noto-sans-mono-bitmap](https://crates.io/crates/noto-sans-mono-bitmap) クレート経由で使用
- Rust クレート: `uefi`, `xmas-elf`, `log`（ローダ）、`spin`, `linked_list_allocator`, `noto-sans-mono-bitmap`（カーネル）

## ライセンス

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のデュアルライセンスです。どちらかを選んで利用できます。
