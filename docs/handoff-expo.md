# 引き継ぎ資料: 学祭展示用リポジトリ

この文書は、学習用リポジトリ `rsos-uefi` から分岐した **学祭展示用リポジトリ** で動く Claude Code 向けの引き継ぎ資料です。
作成日: 2026-11-29 / 分岐元: `my282/rsos-uefi`（分岐時点のコミット: `652e6d1 minimum boot loader`）

**最初のセッションでやること:** この文書を読み、内容をもとにこのリポジトリ用の `CLAUDE.md` を新しく書き起こす（分岐元の `CLAUDE.md` はそのままでは使えない。理由は §2）。書き起こす前に §8 の「ユーザーに確認すること」を聞く。

---

## 1. このリポジトリの目的

- 大学の学祭で展示する自作 OS（Rust 製、x86_64、UEFI ブート）。
- GitHub で公開し、来場者や他の人がソースを見られるようにする。
- 分岐元 `rsos-uefi` は **ユーザーが自分の手で OS 自作を学ぶためのリポジトリ** として今後も別に続く。展示用はこちらで独立して進める。両者の間で変更を同期する予定はない（分岐元に PR を送ったり、分岐元から取り込んだりしない。必要になったらユーザーが判断する）。

## 2. 分岐元との一番大きな違い: 役割

| | 分岐元 `rsos-uefi` | このリポジトリ |
|---|---|---|
| コードを書く人 | ユーザー本人（Claude はメンター。ヒントは疑似コードまで） | **Claude が書いてよい**（バイブコーディング） |
| 目的 | 理解・学習 | 展示で動くものを見せる |
| 進め方 | `docs/README.md` のチェックリストを1つずつ | 展示に必要なものから優先 |
| チャット分割 | `chats/p<N>-<NN>-<name>/` ごとに起動 | 不要（`chats/` は削除してよい） |

分岐元の `CLAUDE.md` には「コードを書くのはユーザー本人」「実装コードは明示的に頼まれたときだけ」というルールがあるが、**このリポジトリでは適用しない**。また、分岐元ディレクトリ用の Claude Code の自動メモリ（「ユーザーが自分でコードを書く」）もこちらには引き継がれない（メモリは起動ディレクトリごと）。

ただし公開リポジトリなので、**どこがユーザーの手書きで、どこが AI 生成かを README で明示する** ことを推奨する（§6）。

## 3. 技術構成（分岐時点）

```
loader/   UEFI ブートローダ  target: x86_64-unknown-uefi   crate: uefi 0.41 (logger, panic_handler, alloc), xmas-elf 0.10, log
kernel/   カーネル           target: x86_64-unknown-none   依存なし
run.sh    ビルド → FAT32 イメージ作成 → QEMU+OVMF 起動 / USB 書き込み / USB からログ回収
docs/     README.md(ロードマップ), decisions.md(設計判断), uefi-reference.md(UEFI 仕様 2.11 要点)
```

- `loader` と `kernel` は **Cargo ワークスペースにせず別々のクレート**。ターゲットが違い、`.cargo/config.toml` と `rust-toolchain.toml` をクレートごとに持つため（`docs/decisions.md`）。ビルドは各ディレクトリで `cargo build`。
- Rust は stable（edition 2024）。nightly 機能は使っていない。
- カーネルのリンク設定（`kernel/.cargo/config.toml`）: `relocation-model=static`, `--image-base=0x100000`。リンカスクリプトは無い。
- エディタ: `.lazy.lua`（gitignore 済み）で rust-analyzer に `linkedProjects = ["loader/Cargo.toml", "kernel/Cargo.toml"]` を渡している。

### 環境
- Arch Linux (Omarchy), `qemu-system-x86_64`, KVM 有効
- OVMF: `/usr/share/edk2/x64/OVMF_CODE.4m.fd` / `OVMF_VARS.4m.fd`
  - `run.sh` はリポジトリルートの `OVMF_CODE_4M.fd` を読む（**gitignore されているのでクローン直後には無い**。`cp /usr/share/edk2/x64/OVMF_CODE.4m.fd OVMF_CODE_4M.fd` が必要）。VARS は毎回コピーし直している。
- `mkfs.fat` (dosfstools), `mtools`, `udisksctl` を使う

### run.sh の使い方
```
./run.sh                   ビルドして QEMU で起動（シリアルは stdio）
./run.sh usb   /dev/sdX1   ビルドして USB の ESP に書き込む（実機テスト用）
./run.sh fetch /dev/sdX1   実機で生成したログ (mmap.txt, gop_info.txt) を hw-logs/<日時>/ に回収
```
USB モードは「リムーバブル・ESP タイプ・ラベル `RSOS`」のパーティション以外を拒否する安全チェック付き。**このチェックは外さないこと**（誤って内蔵ディスクに書かないため）。

起動ディスクは QEMU の vvfat (`fat:rw:`) ではなく、毎回作り直す FAT32 イメージ `disk.img`。vvfat ではゲストからの書き込みが正しく反映されなかったため（`docs/decisions.md`）。ESP 内の配置は `\EFI\BOOT\BOOTX64.EFI` と `\kernel.elf`。

## 4. 分岐時点の状態

### できていること（ローダ、ユーザーの手書き）
1. ログ出力（`uefi::helpers::init`）
2. メモリマップを取得してログ出力 + ESP の `\mmap.txt` に書き出し
3. GOP を探して（DevicePath を持つハンドルを選ぶ）フレームバッファ情報をログ + `\gop_info.txt` に書き出し
4. 画面を白で塗り、左上 100×100 を色付きで塗る（`Rgb` / `Bgr` に対応、`Bitmask` / `BltOnly` はエラー）
5. `\kernel.elf` を読み、PT_LOAD の範囲を計算して `allocate_pages(AllocateType::Address(..))` で確保し、各セグメントをコピー＋BSS をゼロ埋め
6. `exit_boot_services(None)` を呼ぶ（戻り値のメモリマップとフレームバッファのアドレスは変数に取っただけで、まだ使っていない）
7. エントリポイントへ `extern "sysv64" fn() -> !` として引数なしでジャンプ

### カーネル
`_start` で `hlt` ループするだけ。引数なし。panic handler は無限ループ。

### 未完了・既知の問題（ローダ）
- **ブート情報をカーネルに渡していない**。フレームバッファ（ベース、サイズ、解像度、stride、ピクセル形式）とメモリマップを渡す構造体の設計が未着手。`exit_boot_services` が返すメモリマップ（`mmap`）を渡せばよい。
- カーネルのスタックは UEFI のスタックのまま。
- ページテーブルも UEFI の恒等マップのまま（カーネルは物理 0x100000 に直接置いている）。
- `allocate_pages` の先頭アドレスがページ境界であることを前提にしている（今のカーネルでは満たされる）。また、実機で 0x100000 付近が空いていない場合は確保に失敗しうる。
- `static KERNEL_BASE` は未使用。
- `mmap.txt` / `gop_info.txt` の書き出しは実機デバッグ用。展示版では不要なら外す。

### 実機で得られた情報（`hw-logs/`）
展示に使う予定の実機と思われるマシンでの GOP 情報:
```
framebuffer pointer: 0xe0000000
resolution: (1366, 768)
pixel format: Bgr
stride: 1376          ← 横幅 1366 と一致しない。描画は必ず stride を使う
```
QEMU (OVMF) では 1280×800, stride 1280, Bgr, フレームバッファ 0x80000000。

## 5. 引き継ぐ設計判断（`docs/decisions.md` より）
- loader / kernel は別クレート。
- 起動ディスクは FAT32 イメージ（vvfat 不使用）。実機の USB メモリに近づけるため。
- ローダの描画は動作確認用。ピクセル形式の抽象化（形式判定は起動時に1回だけ、ピクセルごとに分岐しない）はカーネル側で行い、ローダはピクセル形式をブート情報として渡す。

新しい判断はこれまでどおり `docs/decisions.md` に理由とともに追記する。

## 6. 公開リポジトリとしての注意
- **著作物を入れない。** `*.pdf` は gitignore 済み（`docs/mikanos.pdf` = 『ゼロからのOS自作入門』、`docs/uefi-reference.pdf` など）。書籍のコードや文章を大きく転載しない。`docs/uefi-reference.md` は仕様の要点まとめ（自作）。
- 個人情報（本名・メールアドレスなど）をコミットやファイルに書かない。コミットの author は GitHub の noreply アドレスになっている。
- `hw-logs/` は実機のメモリマップ等。公開して困るものではないが、コミットするかはユーザーに確認する（gitignore 推奨）。
- README に、来場者向けの説明（何ができる OS か、ビルド方法、スクリーンショット）と、**手書き部分（ローダの初期実装、分岐元コミットまで）と AI 生成部分の区別** を書く。
- ライセンスが未設定。公開前にユーザーに決めてもらう（MIT / Apache-2.0 デュアルが Rust では一般的）。

## 7. 展示に向けて（たたき台）
展示の内容はまだ決まっていない。以下は候補で、優先順位はユーザーと決める。

**最低限（ブートが完結する）**
1. ブート情報構造体を定義（`#[repr(C)]`、loader と kernel で共有。共有方法は別クレート化かファイルのコピーか要決定）
2. カーネルへブート情報を引数にしてジャンプ
3. カーネルでフレームバッファに描画、シリアル (COM1) 出力、panic 時に画面へメッセージ

**見栄えのため**
- フォント描画とコンソール、起動ロゴ
- キーボード入力（PS/2。実機の USB キーボードが PS/2 エミュレーションで動くかは要確認。駄目なら xHCI が必要で重い）
- タイマ割り込みとアニメーション、簡単なシェルやデモ

**展示特有の要件**
- 長時間放置しても落ちない／落ちたら分かる（panic 画面）
- 実機（上記 1366×768 のマシン）で確実に起動すること。QEMU だけで確認して終わらない。`./run.sh usb` で書き込み → 実機で確認、を節目ごとに行う
- 何も触らなくても見て面白い画面（デモモード）があるとよい

参考実装: `bootloader` クレート 0.11 の UEFI 部分、『ゼロからのOS自作入門』、Writing an OS in Rust (https://os.phil-opp.com/)。

## 8. ユーザーに確認すること（最初のセッションで）
- 学祭の日程（締め切り）と、展示で何を見せたいか
- ローダもこちらで Claude が書き換えてよいか（手書き部分をそのまま残したいか）
- リポジトリ名とライセンス
- 展示に使う実機（`hw-logs/` のマシンと同じか）、キーボードは USB か
- `hw-logs/` をコミットするか
