# ネイティブ CLI の配布

Native release builds record the engine commit through the shared
[build provenance rules](../CONTRIBUTING.md#build-provenance). Packaging smoke tests
require `--version` to match the checkout SHA without a dirty suffix. Wasm builds
embed their own engine revision in generated HTML using the same build script.

素材を含まない Wasm エンジンの配布は、別の [Wasm engine release](browser-engine.md#standalone-engine-without-artwork) workflow で行います。

## v0.2.1 の変更点

- 構成図ではリソースの短い名前を大きく表示し、完全なアドレスを併記します。削除と置換は凡例でも強調します。
- HTML ビューアーでは操作別の件数を選ぶと対象を確認できます。選択したリソースに関連する線を強調し、大きな図ではズームに応じて表示する情報量を調整します。
- 配色は OS の設定に追従します。ビューアーでライトとダークを切り替えられます。以前生成した自己完結型 HTML に変更を反映するには、v0.2.1 で再生成してください。

## v0.2.0 の変更点と互換性

- Terraform の生の state v4 と `terraform show -json` の state に対応しました。解決できない依存先は `--diagnostics` で確認できます。
- `--format mermaid` で構成や差分を Markdown に出力できます。環境ごとの比較には `diff --environment` を使えます。
- 比較結果に根拠の不足がある場合、JSON の `limitations` と `--detailed-exitcode` の終了値 1 を確認してください。
- HTML の表示状態をブラウザ内に任意で保存できます。公開 Rust API の `OutputFormat` には `Mermaid` が加わるため、全列挙値を扱うコードは分岐を追加してください。

CLI の公開と Action のタグ更新は別の手順です。CLI の公開だけでは、既存の Action タグが使う CLI は変わりません。
公開後は Linux x64 アーカイブの SHA-256 を `SHA256SUMS` と GitHub の asset digest に照合してから、Action の `bundled` の版と SHA-256 を同時に更新してください。

## 公開版の入手

操作別の強調表示とダークモードに対応する [CLI v0.2.1](https://github.com/ritz-p/planorama/releases/tag/v0.2.1) を使用します。
[GitHub Releases](https://github.com/ritz-p/planorama/releases) に対象タグの assets が
あることを確認してください。CI の artifact は検証用で、公開リリースではありません。

## 対応環境

| OS / architecture | archive の target 部分 | 検証 runner / 実行環境 |
| --- | --- | --- |
| Linux x86_64 | `x86_64-unknown-linux-gnu` | Ubuntu 22.04、glibc 2.35 以上、system libgcc |
| Windows x86_64 | `x86_64-pc-windows-msvc` | Windows Server 2022、Windows 10 以降向け |
| macOS arm64 | `aarch64-apple-darwin` | macOS 15 以上 |
| macOS x86_64 | `x86_64-apple-darwin` | macOS 15 以上 |

macOS の両 architecture はそれぞれ native runner で検証します。
[GitHub runner 対応表](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
に合わせて `macos-15` / `macos-15-intel` を使用します。
Alpine/musl、Linux arm64、Windows arm64、32-bit 向けは提供しません。
バイナリの署名・macOS notarization は行いません。

## ダウンロードと実行

ファイル名は `planorama-v<VERSION>-<TARGET>.tar.gz` です。
同じ release から archive と `SHA256SUMS` を取得します。
チェックサムは破損検出用で、署名による真正性保証ではありません。
以下では `0.2.1` を使用します。ほかの版を選ぶ場合は、その版のタグから先頭の `v` を除いた値に置き換えてください。

Linux:

```sh
version=0.2.1
target=x86_64-unknown-linux-gnu
archive="planorama-v${version}-${target}.tar.gz"
base="https://github.com/ritz-p/planorama/releases/download/v${version}"
curl -fLO "$base/$archive"
curl -fLO "$base/SHA256SUMS"
grep "  $archive\$" SHA256SUMS | sha256sum -c -
tar -xzf "$archive"
cd "planorama-v${version}-${target}"
./planorama --version
./planorama --help
```

macOS は上記の `target` を Apple Silicon では `aarch64-apple-darwin`、
Intel では `x86_64-apple-darwin` にし、チェックサムの行を次に置き換えます。
検証失敗時は展開・実行せず、再取得してください。

```sh
grep "  $archive\$" SHA256SUMS | shasum -a 256 -c -
```

Windows PowerShell（OS 付属の `tar.exe` を使用）:

```powershell
$version = '0.2.1'
$stem = "planorama-v$version-x86_64-pc-windows-msvc"
$archive = "$stem.tar.gz"
$base = "https://github.com/ritz-p/planorama/releases/download/v$version"
Invoke-WebRequest "$base/$archive" -OutFile $archive
Invoke-WebRequest "$base/SHA256SUMS" -OutFile SHA256SUMS
$lines = @(Get-Content SHA256SUMS | Where-Object { $_.EndsWith("  $archive") })
if ($lines.Count -ne 1) { throw 'Missing or duplicate checksum' }
$expected = ($lines[0] -split '  ')[0]
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ine $expected) { throw 'Checksum mismatch' }
tar -xzf $archive
if ($LASTEXITCODE -ne 0) { throw 'Extraction failed' }
Set-Location $stem
.\planorama.exe --version
.\planorama.exe --help
```

archive には本体、`LICENSE`・`LICENSE-MIT`・`LICENSE-APACHE`、依存クレートと Rust runtime のライセンス・通知、
`README.txt` が含まれます。実行には Rust・Docker・Node.js は不要です。
本体は MIT または Apache-2.0 を選択できるデュアルライセンスです。第三者素材には各通知が適用されます。
`pratt 0.4.0` は crate にライセンスファイルがないため、manifest の MIT 宣言・著者と
[同梱補足](../third-party/pratt-0.4.0.txt) を使用します。
`wasip2 1.0.1+wasi-0.2.4` は crate に記録された上流リビジョンの
[MIT ライセンス原文](../third-party/wasip2-1.0.1.txt)を同梱します。
未確認の欠落は packaging を失敗させます。
既存の plan JSON からの生成には Terraform も不要です。provider evidence の
追加要件は [入力と account の検証](provider-evidence.md) を参照してください。

## 開発者向け公開手順

`Native release` は Rust 1.85.1、コミット済み `Cargo.lock`、`--locked` でビルドします。
固定 toolchain/target を使った再ビルド手順を提供しますが、runner image、system linker、
archive の時刻まで固定した byte-for-byte reproducible build は保証しません。
各 native runner で archive を展開し、元ファイルとの一致、`--version` / `--help`、
小規模 fixture の SVG/HTML、state の JSON と匿名 Mermaid、差分・環境比較を検証します。その後全4対象の archive/checksum を照合します。
起動方法は `workflow_dispatch` のみです。PR 更新・通常 push・version tag の push では
ビルドも公開も行いません。通常の手動実行は `publish: false`（既定値）で、
選択した branch/tag のビルド・パッケージ・検証だけを行います。
公開には、既存の一致する stable version tag を ref に選び、`publish: true` を明示します。
branch からの公開要求や version mismatch は4対象のビルド前に拒否します。
公開制御の軽量 Node テストは、通常 PR の Workflow Tests でも実行します。

公開を依頼された場合は以下を順に行います。

1. 配布変更を main へマージし、公開予定のコミットを決めます。
2. `Cargo.toml` の version と `vMAJOR.MINOR.PATCH` タグの一致を確認します。
   初期は stable version のみを扱い、pre-release tag は拒否します。
3. 公開予定の同じコミットで通常テストを確認します。
   [Layout quality](ci.md#layout-quality-comparison-390) も同じ SHA の成功を確認し、
   なければ対象 ref で手動実行して checkout SHA を照合します。
4. 公開を依頼された場合に限り、そのコミットに version tag を作成・push します。
5. 作成した tag を ref に選び、`publish: true` で Native release を手動実行します。
   例えば `gh workflow run release.yml --ref v0.2.1 -f publish=true` です。
   実行画面の ref が対象 tag で、checkout SHA が公開予定の commit と一致することを確認します。
   全 target build と集約検証が成功すると、draft release を作成し、
   archive と `SHA256SUMS` をアップロードします。API の SHA-256 digest・size と
   asset 一覧を確認してから公開します。job ごとの権限は build/verify が read、publish のみ write です。
6. 公開 assets を取得し、チェックサムと案内を確認します。README とこの文書のリンク、対応環境、バージョンの例を確認します。

一部 target の失敗は集約・公開を停止します。version mismatch はビルド前に拒否します。
同一 ref の実行は直列化し、既存 release（draft を含む）がある場合は変更せず失敗します。
公開済み assets を上書きせず、修正配布は新バージョンにします。
アップロード途中の失敗は draft に留まります。復旧時は人が draft のタグ・assets・
失敗理由を確認し、未公開 draft を削除してから、同じタグを ref に選び `publish: true` で
run 全体を手動で再実行します。
公開完了後の再実行も既存 release を検出して停止するため、正常な既存配布に影響しません。

公開制御のテストは `node --test tests/ci/release.test.cjs`、Linux のパッケージ確認は
Docker 内で `cargo build --release --locked --target x86_64-unknown-linux-gnu` の後、
`node .github/scripts/release.cjs x86_64-unknown-linux-gnu` を実行します。

## Action v1

CLI の `vX.Y.Z` と Action の `action-v1.MINOR.PATCH` は別に管理します。[Version Planorama Action](../.github/workflows/action_version.yml) の `publish: true` は版別タグと移動タグ `v1` だけを更新します。GitHub Release の作成と Marketplace 掲載は別の操作です。

### タグの検証と更新

[README の導入例](../README.md#github-actions-quickstart) は、検証時点で公開済みの最新の版別タグを使います。次の版を準備するときは、導入例の checkout をそのタグの 40 桁の SHA に合わせ、state とリスク分析の例、Action 定義へのリンクも同じ版に揃えます。移動タグを説明する plan の例は `@v1` を使います。未公開のタグや「現在の公開版」という表記は避けます。

プレビューと公開の両方で、対象コミットの README 内の4例（ブロック形式の YAML）を検査します。固定版の入力名はその版の `action.yml`、移動タグの入力名は更新候補と照合します。例の構成を変える場合は [検査処理](../.github/scripts/action-readme.cjs) と回帰テストも確認してください。公開済みタグの README は後から main を更新しても変わりません。

1. main から上記 workflow を手動実行します。既存版より新しい `tag` を入力し、`publish: false` のままジョブサマリーの候補タグと SHA、テスト結果を確認します。ソース版と Linux x64 の `bundled` 版で同じサンプルを描画し、HTML の操作別表示とテーマ選択の要素、置換1件、リスクレポートの一致を検証します。利用側のパス解決や配布物の互換性を確認するには、[別リポジトリでの検証](ci.md#action-consumer-check)を参照してください。
2. 同じ SHA の通常テストと、[Layout quality](../.github/workflows/layout_quality.yml) の手動実行で `Compare final layouts` が成功したことを確認します。成功結果がなければ手動実行し、checkout SHA を照合します。**Action のタグ更新が承認されるまではここで止めます。**
3. 承認後、同じ `tag` と検証済みの 40 桁の `expected_sha` を指定し、main から `publish: true` で実行します。main が進んだ場合はプレビューからやり直します。
4. [タグ一覧](https://github.com/ritz-p/planorama/tags)で版別タグと `v1` が検証済み SHA を指すことを確認します。更新を拒否された場合は、直前の版別タグと `v1` の一致、タグ保護、実行ログを確認します。既存の版別タグは動かしません。

### Marketplace への初回掲載と更新

**Marketplace 掲載には別途承認が必要です。** 所有者は[公式の掲載要件と操作手順](https://docs.github.com/en/actions/how-tos/create-and-publish-actions/publish-in-github-marketplace)を確認してください。初回は公開リポジトリの構成、ルートの `action.yml`、一意な表示名、2要素認証、GitHub Marketplace Developer Agreement への同意状況を確認します。規約への同意は所有者が判断します。

1. 掲載承認後、[Releases](https://github.com/ritz-p/planorama/releases) で対象版の下書きを開きます。なければ **Draft a new release** から上で確認した **既存の版別タグ** を選びます。移動する `v1` と CLI タグは使いません。
2. **Publish this Action to the GitHub Marketplace** を選び、メタデータのエラー・警告を解消します。主カテゴリ、タイトル、変更点、対応する入力と CLI の制約を確認します。次版も同じ表示名で、新しい版別タグごとに掲載を選択します。
3. CLI の配布先を維持するため、Action を Latest に指定せず、対象タグと SHA を再確認して **Publish release** を実行します。掲載ページの導入例、版別タグと `@v1` の動作、[Latest](https://github.com/ritz-p/planorama/releases/latest) と README の CLI リンクから配布物に到達できることを確認します。
4. 中断時は Release と掲載ページの状態を確認し、下書きが残っていればそこから再開します。公開済みで掲載だけが未完了なら対象 Release の編集画面で掲載設定を確認します。ファイルの修正が必要なら新しい版で再検証します。掲載を取り下げる場合は対象 Release ごとに掲載のチェックを外し、**Update release** で保存します。
