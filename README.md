# rsos-expo

Rust で書いた x86_64 / UEFI 向けの自作 OS です。学園祭（2026-12-06）での展示用に作っています。

電源を入れると UEFI のブートローダがカーネルを読み込み、カーネルが起動ログを表示したあと、放置して眺めるデモ（3つのシーンが20秒ごとに切り替わる）を表示し続けます。
PS/2 キーボード（またはそれとして見える USB キーボード）があれば、`←` `→` でシーン切り替え、`Space` で一時停止、`R` で再起動、`H` でヘルプです（QEMU では使えますが、展示に使うノート PC ではキー入力が届かないため、キーボードなしで動かしています）。

| 起動画面 | 星空とワイヤーフレーム |
|---|---|
| ![起動画面](docs/images/boot.png) | ![星空とワイヤーフレーム](docs/images/demo-space.png) |
| **スピログラフとリサージュ曲線** | **回転する立体** |
| ![スピログラフ](docs/images/demo-curves.png) | ![回転する立体](docs/images/demo-solids.png) |

### できること
- UEFI ブートローダ（自作）: メモリマップと GOP フレームバッファを取得し、カーネル ELF を読み込んでジャンプ
- カーネル: フレームバッファ描画（バックバッファ、フォント、テキストコンソール）、COM1 シリアル出力、
  自前の GDT / TSS / IDT と CPU 例外の表示、Local APIC タイマ（1000Hz）、PS/2 キーボード、デモ
- 何かあれば赤い画面（KERNEL PANIC）に原因を表示して止まる
- 展示用に 3 分ごとに自動で再起動する（`RSOS_REBOOT_SECONDS=0 ./run.sh` で無効。`R` キーで即再起動）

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

`./run.sh test 20` で画面を出さずに 20 秒動かし、`out/screen.png` と `out/serial.log` を保存します。

## 使っているもの

- 展示では所属団体のロゴを表示していますが、ロゴ画像はこのリポジトリに含めていません（`images/` に置くとビルド時に埋め込まれます。なければロゴなしで動きます）
- フォント: [Noto Sans Mono](https://fonts.google.com/noto/specimen/Noto+Sans+Mono)（SIL Open Font License 1.1）を [noto-sans-mono-bitmap](https://crates.io/crates/noto-sans-mono-bitmap) クレート経由で使用
- Rust クレート: `uefi`, `xmas-elf`, `log`（ローダ）、`spin`, `linked_list_allocator`, `noto-sans-mono-bitmap`（カーネル）

## ライセンス

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のデュアルライセンスです。どちらかを選んで利用できます。
