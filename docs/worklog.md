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

## 段階1のレビュー（2026-11-29）
サブエージェントで `a71807f..c976648` をレビュー。ABI・メモリマップの読み方・stride に問題なし。指摘への対応:
1. panic がフレームバッファ登録前だと画面に出ない → 登録を `_start` の最初に移動（2-01 のコミット）
2. カーネルを LOADER_DATA で確保 → NX を付けるファームウェアで落ちうるので LOADER_CODE に（loader-changes.md #6）
3. シリアルのループバック試験で受信を待っていない → LSR の DR を待つように
4. 送信待ちのタイムアウトが1バイトごと → 一度タイムアウトしたら以降は出力を捨てる
5. カーネルが UEFI のスタック（BOOT_SERVICES_DATA）のまま → ヒープは CONVENTIONAL だけを使うので今は安全。**3-01 で自前スタックに切り替える**
6. フレームバッファの size と stride×height を照合していない → `init_early` で照合し、超える分の行を描かない

## 2-01 描画の土台（2026-11-29）
- `kernel/src/memory.rs`: メモリマップの CONVENTIONAL（1MiB 以上）から 32MiB を探してヒープにする（`linked_list_allocator`）。QEMU では 0x1780000。
- `kernel/src/framebuffer.rs`: `Canvas`（バックバッファ）に描いて `present` / `present_rows` で VRAM へ転送する。
  ピクセル形式はシフト量で表し、`init_early` で1回だけ決める。panic 用に VRAM 直書きの `direct_fill_*` も残した。
  描画: 点・矩形・縦グラデーション・1bit 画像・スクロール。
- カーネルの dev ビルドを opt-level=2 にした（ピクセル単位のループが遅いため）。
- QEMU の `QEMU_RES=1366x768` は表示幅が 1360 に丸められて斜めにずれる（OVMF は stride 1366 と報告する）。QEMU 側の問題で、
  1280x800 と 1368x768 では正しく描けることを確認した。**1366 での確認は実機で行う。**

## 2-02 フォントとコンソール（2026-11-29）
- フォントは `noto-sans-mono-bitmap`（Noto Sans Mono, OFL。16/24/32px, Regular/Bold, ASCII のみ）。濃さ付きなので背景と混ぜて描く（アンチエイリアス）。
- `kernel/src/font.rs`: `Font`（NORMAL/LARGE/TITLE）、`draw_char_with` / `draw_str`。
- `kernel/src/console.rs`: 矩形領域のテキストコンソール。折り返し・スクロール（`Canvas::scroll_up` を矩形対応に）、`print!` / `println!`（シリアルにも出す）、`set_color`。
- panic 画面: VRAM 直書きで「KERNEL PANIC」とメッセージを表示（ロックもヒープも使わない）。QEMU で確認。
- 残した課題: console は SCREEN のロックを取るので、割り込みハンドラから println! するとデッドロックしうる（3-01/3-02 で割り込み禁止区間を入れる）。

## 2-03 起動ロゴ（2026-11-29）
- `kernel/src/boot_screen.rs`: 上部にロゴ（歯車風のエンブレム＋「rsos」＋説明）、その下を起動ログのコンソールにする。
- `boot_screen::step(名前, 処理)`: 「[    ] 名前」を出してから処理し、終わったら「[ OK ]」に書き換える。**実機で止まったら、最後の「[    ]」の行が止まった場所。**
- COM1 がない場合は「[ -- ] Serial port (COM1): not found」と出す。
- `Canvas::fill_circle` / `draw_ring`（アンチエイリアス付き）、`Font::draw_str_scaled`（拡大文字。ドット感が出る）を追加。数学関数に `libm`。

## 3-01 GDT / IDT と例外（2026-11-29）
- `_start` を naked 関数にし、カーネル自身のスタック（static 256KiB）に切り替えてから `kernel_main` を呼ぶ（段階1レビュー #5 を解消）。
- `kernel/src/interrupts.rs`:
  - GDT（null / コード / データ / TSS）と TSS。ダブルフォルトは IST1（16KiB の別スタック）で受ける。
  - IDT: ベクタ 0〜47・48（APIC タイマ用）・255（スプリアス）の入口を naked 関数で作り、共通入口でレジスタを保存して `dispatch` を呼ぶ（stable では x86-interrupt ABI が使えないため）。
  - CPU 例外は panic 画面に例外名・エラーコード・RIP・CR2・レジスタを表示して停止。`int3` は表示して続行（起動時に1回呼んで復帰経路を確認している）。
  - `set_handler(vector, fn)` でハードウェア割り込みのハンドラを登録できる。`without_interrupts`。
- `print!` / `serial_print!` はロック中に割り込みを止めるようにした（割り込みハンドラからの出力でデッドロックしないため）。
- `RSOS_FAULT_TEST=1` で Page Fault を起こすテスト。QEMU で例外画面を確認。
- 残した課題: スタックにガードページがないので、スタックあふれはダブルフォルトにならず静かにメモリを壊す（ページテーブルを作らない方針なので許容）。

## 段階2のレビュー（2026-11-29）
サブエージェントで `27bc21d~1..29a083b` をレビュー。メモリ安全性・境界計算・ヒープ領域選択に問題なし。指摘への対応:
1. コンソールが1文字ごとに画面幅いっぱい・スクロールでコンソール全体を VRAM へ転送 → `present_rect` を作り、文字1個ぶん／コンソール領域だけ転送。
   実機の VRAM がキャッシュ無効だと遅い可能性があるので、起動ログに「full-screen present: X ms」を出す（**12/1 に確認**。QEMU では 0.3ms）。
2. 割り込みとのロック競合 → 3-01 で print 系は対応済み。「割り込みハンドラでは描画もメモリ確保もしない」を decisions.md に記載。
3. panic 時はシリアルより先に画面を描く（実機に COM1 がないかもしれないため）。CPU 例外の経路も `fatal` で二重防止済み。
4. `step` の `\r` 上書きは処理中に println すると位置がずれる → 表示が崩れるだけなので見送り。

## 3-02 タイマ割り込み（2026-11-29）
- `kernel/src/timer.rs`: Local APIC タイマ（周期モード 1000Hz, ベクタ 48）。xAPIC / x2APIC の両対応（ファームウェアの設定を引き継ぐ）。
- 8259 PIC は 32〜47 に付け直して全マスク。
- 較正: PIT channel 2 で 10ms 測る → ダメなら CPUID 0x15/0x16 → それもなければ 100MHz と仮定。起動ログに方式を出す。
  QEMU(KVM) では PIT 較正で 1000Hz、`sleep_ms(1000)` が 1004ms。`RSOS_NO_PIT=1` で代替経路（KVM では Guess）を確認。
- `timer::ms()` / `sleep_ms()`。

## 3-03 デモアニメーション（2026-11-29）
- `kernel/src/demo.rs`: 起動ログのあと 3 秒でデモへ。20 秒ごとに3シーンを切り替える（約 30fps、全画面をバックバッファに描いて present）。
  1. 星空（400 個）と回転する立方体・正八面体のワイヤーフレーム
  2. プラズマ（正弦表 + パレット、4x4 ブロック単位。ピクセルごとの浮動小数計算はしない）
  3. ライフゲーム（8px セル、トーラス。動きが止まったら種をまき直す。セルの年齢で色が変わる）
- 下に情報バー: シーン名、CPU 名（CPUID）、解像度、FPS、稼働時間。
- `Canvas::draw_line`（Bresenham）/ `draw_line_thick` を追加。
- プラズマで負の値を usize に変換してオーバーフロー → panic 画面が出て発見・修正。
- QEMU のスクリーンショットで線が水平に途切れて見えるのは、転送途中を撮っているため（ティアリング）。

## 4-01 / 4-02 キーボード入力と操作（2026-11-29）
- `kernel/src/keyboard.rs`: PS/2 キーボードをポーリングで読む（スキャンコードセット1、E0 拡張対応、離したコードとマウスのデータは捨てる）。
  8259 PIC は止めていて、IRQ1 を使うには I/O APIC（ACPI の解析）が要るので、割り込みは使わない。デモの待ち時間（1ms ごと）に読む。
  コントローラがない（0xff）場合は何もしない。
- デモの操作: ←/→（n/p）でシーン切り替え、1〜3 で選択、Space で自動切り替えの停止/再開、H でヘルプ、Esc でヘルプを閉じる。
  コマンド入力のシェルは作らず、4-02 はこれで済ませた。
- `run.sh test` に `TEST_CMDS="sendkey right;sendkey h"` を追加（スクリーンショット前に QEMU モニタのコマンドを送る）。QEMU で全操作を確認。
- **12/1 の確認事項:** 展示機の USB キーボードが PS/2 として見えるか（ファームウェアのレガシー USB サポート次第）。見えなくてもデモは自動で回る。

## 3-04 長時間テスト（2026-11-29）
- `./run.sh soak [分]` を追加（イメージをコピーして QEMU を長時間動かし、1分ごとに `out/soak/` へスクリーンショット）。
- QEMU で 30 分: panic なし、30fps 維持、稼働時間は実時間とずれなし（1分ごとの撮影で uptime がちょうど1分ずつ進む）。
- 計算のオーバーフローはレビューでも確認（数日単位でも問題なし）。実機での長時間テストは 12/1。

## 段階3・4 + 実機目線のレビュー（2026-11-29）
サブエージェントで `b3859f2~1..f79d9f5` とカーネル全体をレビュー。割り込み入口・GDT/TSS・x2APIC 対応に問題なし。指摘への対応:
1. IDT が 0〜48, 255 しかなく、I/O APIC もマスクしていない → 全 256 ベクタに入口を作り、知らない割り込みは数えて EOI。I/O APIC の全エントリと LVT（タイマ・熱・性能・LINT0・エラー）をマスク。
2. TPR を初期化していない → 0 にする。タイマが来ない場合は `check_ticking` が APIC の状態を panic 画面に出す（無限待ちしない）。
3. CPUID での代替較正が Skylake〜Comet Lake で約 4 倍ずれる → CPUID 0x15 の ECX=0 なら 24MHz とみなす。
4. PIT 較正の妥当性チェック → 開始直後の OUT2 と結果の範囲を確認。
5. VRAM が UC だと全画面転送が遅い → 12/1 に `full-screen present` と fps を実測してから判断（PAT で WC 化は大きめの作業）。
6. ローダが ESP 書き込み失敗で panic → 警告を出して続行（loader-changes.md #7）。
7. 実機確認用に、CPU の family/model、CPUID 0x15/0x16、APIC_BASE、TPR の初期値、フレームバッファの MTRR 種別を起動ログに出す（`kernel/src/diag.rs`）。
- 自分の不具合: `run.sh test` の `TEST_CMDS` 処理が `set -e` で途中終了し、QEMU が止まらなかった → 修正。

## 6-01 の一部（2026-11-29）
- README に説明とスクリーンショット（`docs/images/`）を追加。
