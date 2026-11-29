# rsos-expo

Rust 製の x86_64 UEFI 向け自作 OS の **学祭展示用リポジトリ**（GitHub で公開: `my282/rsos-expo`）。
学習用リポジトリ `rsos-uefi` のコミット `652e6d1 minimum boot loader` から分岐した。分岐元とは同期しない。
経緯の詳細は `docs/handoff-expo.md`。

## 目標
- **締め切り: 2026-12-06（学祭当日）。** それまでに展示できる状態にする。
- 見せたいのは「OS が起動して動いている様子」。起動ロゴ＋デモアニメーションが出れば十分。
- **GUI（ウィンドウシステム）は作らない。**
- キーボード入力は最後に余裕があれば足す。**キーボードなしで展示が成立すること** を先に目指す。
- 展示機は `hw-logs/` のマシンと同機種（同一個体とは限らない）。1366×768、stride 1376、Bgr。
  実機で確実に起動することが最優先。節目ごとに `./run.sh usb` で書き込み、実機で確認する。

## 進め方（重要）
- **Claude がコードを書いてよい。** 分岐元の「ユーザーが書き、Claude はメンター」ルールは適用しない。
- **ただし `loader/` はユーザーの手書きコード。なるべくそのまま残す。**
  - ローダの変更に事前の了承は不要。そのかわり **変更するたびに `docs/loader-changes.md` に記録する**（何を・なぜ・どのコミットで。変更と同じコミットに含める）。ユーザーが後でまとめて確認する。
  - 変更は最小限にし、新しい処理はなるべく別関数・別モジュールに追加する形にする。手書きのコードを消したり書き換えたりするときは、記録に「元のコードがどうだったか」も書く。
  - 手書き時点の状態はタグ `handwritten-loader`（= `652e6d1`）。差分は `git diff handwritten-loader -- loader/` で見られる。
- 展示に必要なものから優先する。進捗は `docs/README.md` の作業リストで管理し、項目が終わるごとにチェックを付けてコミットする。
- 設計判断は `docs/decisions.md` に理由とともに追記する。
- QEMU だけで確認して終わらない。実機での確認が必要な変更はそう明記してユーザーに頼む。

## チャットの分け方
- Claude Code のチャット履歴は起動ディレクトリごとに保存されるので、`docs/README.md` の作業リストの **1項目ごとに** `chats/` 以下にディレクトリを作り、そこで `claude` を起動する。
  - 命名: 作業リストの「チャット」列の名前（`chats/p<段階>-<番号2桁>-<短い英語名>/`、例: `chats/p1-01-boot-info/`）
  - 項目が終わったら、Claude が次の項目のディレクトリを作って案内する（中身は `.gitkeep` のみ）。先の項目の分をまとめて作らない。
  - 作業中に項目の分け方を変えたくなったら、作業リストを更新してからディレクトリを作る。
- nvim (claudecode.nvim) から起動した場合は、`.lazy.lua` の `cwd_provider` により名前順で最後の `chats/` ディレクトリで起動する。
- `chats/` 以下で起動していても、作業対象はリポジトリルート（`../../`）。ファイル操作・`run.sh` 実行はルート基準で行う。

## 構成
```
loader/   UEFI ブートローダ  target: x86_64-unknown-uefi  (uefi 0.41, xmas-elf 0.10, log)  ← ユーザー手書き
kernel/   カーネル           target: x86_64-unknown-none
run.sh    ビルド → FAT32 イメージ作成 → QEMU 起動 / USB 書き込み / USB からログ回収
docs/     README.md(ロードマップ), decisions.md(設計判断), uefi-reference.md(UEFI 仕様 2.11 要点)
```
- `loader` と `kernel` は Cargo ワークスペースにしない別クレート（ターゲットごとに `.cargo/config.toml` と `rust-toolchain.toml` を持つ）。ビルドは各ディレクトリで `cargo build`。
- Rust stable / edition 2024。nightly 機能は使わない。
- カーネルは `relocation-model=static`, `--image-base=0x100000`。リンカスクリプトなし。

## 実行
```
./run.sh                   ビルドして QEMU で起動（シリアルは stdio）
./run.sh usb   /dev/sdX1   ビルドして USB の ESP に書き込む（実機テスト用）
./run.sh fetch /dev/sdX1   実機で生成したログを hw-logs/<日時>/ に回収
```
- 事前に `cp /usr/share/edk2/x64/OVMF_CODE.4m.fd OVMF_CODE_4M.fd`（gitignore 済み）。
- **`run.sh usb` の安全チェック（リムーバブル・ESP タイプ・ラベル `RSOS` 以外を拒否）は絶対に外さない。**
- ESP 配置: `\EFI\BOOT\BOOTX64.EFI`, `\kernel.elf`。

## 公開リポジトリとしての注意
- 著作物（書籍 PDF やそのコード・文章の大きな転載）を入れない。`*.pdf` は gitignore 済み。
- 個人情報（本名・メールアドレス等）をファイルやコミットに書かない。
- `hw-logs/` はコミットしない（gitignore 済み）。
- `README.md` で、手書き部分（`loader/` の初期実装＝分岐元コミットまで）と AI 生成部分を区別して書く。
- ライセンス: MIT OR Apache-2.0。

## 環境
- Arch Linux (Omarchy), `qemu-system-x86_64`（KVM 有効）, `mkfs.fat`, `mtools`, `udisksctl`
- OVMF: `/usr/share/edk2/x64/OVMF_CODE.4m.fd`, `OVMF_VARS.4m.fd`

## 参考資料
- `docs/uefi-reference.md`: UEFI 仕様 2.11 の要点まとめ。UEFI の仕様で迷ったらまずここ
- 『ゼロからのOS自作入門』PDF: `~/Documents/mikanos.pdf`（PDF のページ番号 = 本のページ番号 + 2。`pdftotext -f N -l M` で必要な章だけ読む）。内容を転載しない
- Writing an OS in Rust: https://os.phil-opp.com/
- uefi-rs: https://docs.rs/uefi
- `bootloader` クレート 0.11 の UEFI 部分
