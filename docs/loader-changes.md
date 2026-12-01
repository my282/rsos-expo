# ローダの変更記録

`loader/` はユーザーの手書きコード（タグ `handwritten-loader` = `652e6d1` の時点）。
それ以降に Claude が加えた変更をここに記録する。ユーザーが後でまとめて確認する。

- 手書き時点との差分: `git diff handwritten-loader -- loader/`
- 確認が済んだ項目は「確認」欄に ✅ を付ける（ユーザーが付ける）。

| # | コミット | ファイル | 変更内容 | 理由 | 確認 |
|---|---|---|---|---|---|
| 1 | `a80fca7` | `loader/Cargo.toml` | `license = "MIT OR Apache-2.0"` を追加 | リポジトリのライセンスに合わせたメタデータ。動作には影響しない | ✅ |
| 2 | [1-01] | `loader/Cargo.toml` | 依存に `boot-info = { path = "../boot-info" }` を追加 | ブート情報構造体を kernel と共有するため | |
| 3 | [1-01] | `loader/src/handoff.rs`（新規） | GOP のモード情報から `FrameBufferInfo` を、ExitBootServices が返すメモリマップから `MemoryMapInfo` を作る関数 | 組み立て処理を main から分けて、手書きの main への変更を小さくするため | |
| 4 | [1-01] | `loader/src/main.rs` | `mod handoff;` を追加。stride をログに出した直後に `handoff::framebuffer_info(&mut go)` を呼ぶ。`exit_boot_services` の直後に `BootInfo` を組み立てる | カーネルにブート情報を渡すため。Bitmask / BltOnly はここで panic（ExitBootServices 前なので画面にエラーが出る） | |
| 5 | [1-01] | `loader/src/main.rs` | エントリポイントの型を `fn() -> !` から `fn(&BootInfo) -> !` に変え、`entry_point(&boot_info)` で呼ぶ。transmute 元の型も `*const ()` に変更 | ブート情報を第1引数（RDI）で渡すため。詳細は下 | |
| 6 | [1-review] | `loader/src/main.rs` | カーネルを置くページの確保を `MemoryType::LOADER_DATA` から `MemoryType::LOADER_CODE` に変更 | ステージ1のレビュー指摘。データ型の領域に NX（実行禁止）を付けるファームウェアだと、カーネルへジャンプした瞬間に例外で落ちる。OVMF では起きないが実機ではありうる | |
| 7 | [5-prep] | `loader/src/main.rs` | `\mmap.txt` と `\gop_info.txt` の書き込みに失敗したとき、`panic!` せずに警告ログを出して続行するように（2か所） | 実機目線のレビュー指摘。展示当日に USB が書き込み禁止だったり FAT が壊れていたりするとカーネルまで行けなくなるため | |
| 8 | [reboot] | `loader/src/handoff.rs`, `loader/src/main.rs`, `boot-info` | `handoff::reset_system_addr()` を追加し、ExitBootServices 前に UEFI ランタイムサービスの ResetSystem のアドレスを取って `BootInfo.uefi_reset_system` で渡す | カーネルから再起動するため（数分おきの自動再起動）。手書きのコードは消していない | |

### #5 の詳細（元のコード）
```rust
let entry_point: extern "sysv64" fn() -> ! =
    core::mem::transmute(entry_addr as *const extern "sysv64" fn());
entry_point();
```

<!-- 手書きコードを消した・書き換えた変更は、表の下に「#N の詳細」として元のコードを残す -->

### #7 の詳細（元のコード、2か所とも同じ）
```rust
match fs.write(path.as_ref(), mmap_contents) {   // 2か所目は gop_contents
    Ok(_) => info!("Wrote into file"),
    Err(e) => panic!("{e}"),
}
```

