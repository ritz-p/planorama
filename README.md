# planorama

[GitHub Actions quickstart (English)](#github-actions-quickstart) · [CLI の入手](#入手導入) · [最短の生成手順](#最短の生成手順) · [構成図の例](#構成図の例)

Review Terraform plans and compare state snapshots in GitHub Actions. Download an interactive diagram, inspect replacements and share a risk report.

Terraform の plan や state から構成図を作る CLI です。SVG・自己完結型 HTML・構成 JSON・Mermaid Markdown を出力できます。HTML は検索・選択・ズームに対応し、生成後はオフラインで開けます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/plan-review-dark.png">
  <img src="docs/images/plan-review.png" alt="Planorama で Replace (1) を選択し、サブネット内で置換される EC2 web[1] を強調した画面" width="1160">
</picture>

**Viewer preview** · [Light](https://github.com/ritz-p/planorama/blob/action-v1.1.0/docs/images/plan-review.png) · [Dark](https://github.com/ritz-p/planorama/blob/action-v1.1.0/docs/images/plan-review-dark.png)

The screenshots show synthetic names and only changed resources. The quickstart shows the full plan with pseudonyms by default.

**変更レビューの例（CLI v0.2.1）**　[サンプル plan](examples/plan.json) を `--changed-only --format html` で描画し、**Replace (1)** を選ぶと、置換される `web[1]` の位置とアドレスが分かります。[HTML ビューアーの操作](docs/viewer.md)も参照してください。上の例はサンプルのリソース名を表示しています。GitHub Action の既定では名前は仮名化されます。

単一 JSON または明示的な state 名を付けた複数 JSON から、アップロードせずに生成する [ブラウザ UI と Wasm API](docs/browser.md) も利用できます。CLI と同じ解析・選択・描画処理を Web Worker 内で実行します。

## GitHub Actions quickstart

Try the offline HTML viewer with a synthetic Terraform plan. You only need
a repository with GitHub Actions enabled and permission to run the workflow.
The sample needs no Terraform installation or cloud credentials.

1. Save this workflow as `.github/workflows/planorama.yml` on your default branch.
2. Open **Actions → Planorama example → Run workflow**.

```yaml
name: Planorama example
on: workflow_dispatch
permissions:
  contents: read

jobs:
  diagram:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
        with:
          repository: ritz-p/planorama
          ref: 74f63685e12f74b6c1b1ea20870f2499d561b40e
          persist-credentials: false
      - uses: ritz-p/planorama@action-v1.1.0
        with:
          plan: examples/plan.json
```

3. Check the run summary for one replacement. Download and extract the
   **planorama** artifact, then open `diagram.html` in a browser.
4. Select **Replace (1)** to outline the affected resource and open its list.
   Select it again to clear the selection. Switch between light and dark themes
   without rerunning the workflow.

**Use your own plan.** Check out your repository instead of Planorama, convert a
saved plan with `terraform show -json tfplan > plan.json`, and set `plan: plan.json`.
Paths are relative to the workspace.

**Choose a version.** The example pins [action-v1.1.0](https://github.com/ritz-p/planorama/blob/action-v1.1.0/action.yml).
Use `ritz-p/planorama@v1` to follow 1.x updates or a reviewed full commit SHA to
pin the exact code. The default build uses Cargo. On Linux x64, add
`binary-version: bundled` under the Planorama step's `with` to skip the build.
In this example, the Action verifies the [CLI v0.2.1](https://github.com/ritz-p/planorama/releases/tag/v0.2.1)
archive against its pinned SHA-256. Both options include the same viewer.

Keep real plans and states private. Pseudonyms still reveal architecture.
Set `summary: 'false'` and `upload-artifact: 'false'` to disable those outputs.
Leave `comment-on-pr` off unless you want same-repository PR comments
(`pull-requests: write`). Generating SARIF locally needs no write access.
Uploading it to GitHub code scanning requires `security-events: write`.

[Plan options](#github-actions) · [State and Mermaid](#state-と-mermaid-を使う) · [Risk checks and SARIF](#リスク判定の詳細設定)

## 構成図の例

[基本 SVG](examples/diagram.svg) · [HTML ビューアー例](examples/viewer.html) · [大型 AWS 例](examples/multi-account/diagram.svg) · [Kubernetes Ingress SVG](examples/kubernetes/ingress.svg) / [HTML](examples/kubernetes/ingress.html)
Google Cloud は、[単一プロジェクトの SVG](examples/google/simple.svg) / [HTML](examples/google/simple.html) と [共有 VPC の SVG](examples/google/shared.svg) / [HTML](examples/google/shared.html) を用意しています。[対応表と再生成手順](docs/resource-support.md#google-cloud)から、google と google-beta の対象バージョンと参照の判定範囲を確認できます。

AzureRM の例は、azemu で取得した Resource Group・VNet・Subnet の [SVG](examples/azurerm/captured.svg) / [HTML](examples/azurerm/captured.html) と、同名 VNet を別 Subscription に置いた合成構成の [SVG](examples/azurerm/network.svg) / [HTML](examples/azurerm/network.html) です。[AzureRM の対応型と再生成手順](docs/resource-support.md#azurerm)で検証範囲を確認できます。

Azure 3 Provider を組み合わせた[ネットワークと RBAC の合成例](examples/azurerm/mixed.svg)では、同名のサブネットがある2つの Subscription のうち、どちらに NIC が接続し、どのグループが Reader 権限を受けるかを確認できます。[検索可能なオフライン HTML](examples/azurerm/mixed.html)で Terraform アドレスを選択できます。

Kubernetes の公開例と再生成手順は [Kubernetes サンプル案内](docs/resource-support.md#kubernetes)を参照してください。

[追加プロバイダの対応表](docs/resource-support.md#provider-specific-reference-rows)には DigitalOcean、Hetzner Cloud、Proxmox、CloudStack、Vultr、Linode、Tailscale、Vault、GitLab、Grafana、MongoDB Atlas、Confluent のほか、OCI、Docker、OpenStack、vSphere、Alibaba Cloud、GitHub、Datadog、Snowflake の対応型と参照例を掲載しています。例えば DigitalOcean のロードバランサーでは、VPC と配信先の Droplet への参照をカード内で区別できます。

[複数プロバイダの図](examples/mixed-platforms.svg)では、明示的な参照から特定できた親の境界内に子を配置します。異なるプロバイダ間の参照は通信の到達性を保証しません。HTML では境界や state ごとのモジュールを選んで折りたためます。境界とモジュールを切り替えると前の種類の折りたたみは解除され、`Expand all` で全体を復元できます。

## 入手・導入

state・Mermaid・環境比較は CLI v0.2.0 から利用できます。

[CLI v0.2.1](https://github.com/ritz-p/planorama/releases/tag/v0.2.1) から、OS に合う archive と同じ release の `SHA256SUMS` を取得してください。[リリース一覧](https://github.com/ritz-p/planorama/releases)と[ソースビルドの手順](CONTRIBUTING.md#開発環境)も参照できます。

| OS / architecture | 配布ファイル名（`<VERSION>` は公開バージョン） |
| --- | --- |
| Linux x86_64（glibc 2.35 以上） | `planorama-v<VERSION>-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86_64（Windows 10 / Server 2022 以降向け） | `planorama-v<VERSION>-x86_64-pc-windows-msvc.tar.gz` |
| macOS 15 以上 / Apple Silicon | `planorama-v<VERSION>-aarch64-apple-darwin.tar.gz` |
| macOS 15 以上 / Intel | `planorama-v<VERSION>-x86_64-apple-darwin.tar.gz` |

[OS 別のダウンロード・SHA-256 確認・展開・起動手順](docs/releases.md#ダウンロードと実行) に従い、展開先で `./planorama --version`（Windows は `.\planorama.exe --version`）を確認します。Linux arm64・Alpine/musl・Windows arm64・32-bit は提供しません。チェックサムは破損確認用で、署名による真正性保証ではありません。

既存の plan JSON を描画するだけなら Rust・Docker・Terraform・Graphviz・Node.js は不要です。本体は [MIT OR Apache-2.0](LICENSE) です。依存ライブラリには各通知が適用されます。AWS 公式アイコンは同梱せず、サービス名で表示します。[旧設定からの移行](docs/icons.md)を参照してください。

## 最短の生成手順

Terraform を初期化済みの作業ディレクトリで、保存済み plan を JSON に変換します。以下は導入した `planorama` を `PATH` に追加した場合の例です。

```sh
terraform plan -out=tfplan
terraform show -json tfplan > plan.json
planorama plan.json -o diagram.svg
planorama plan.json --format html -o diagram.html
```

`diagram.svg` または `diagram.html` をブラウザで開きます。バイナリを `PATH` に追加しない場合は `planorama` を展開先の実行ファイルへのパスに置き換えてください。カレントディレクトリに置いた場合は Linux/macOS で `./planorama`、Windows で `.\planorama.exe` です。

Windows PowerShell 5.1 では、JSON 変換行を次に置き換えます。`cmd` のリダイレクトで Terraform の UTF-8 出力を直接保存し、PowerShell による文字列への変換を避けます。

```powershell
cmd /d /c "terraform show -json tfplan > plan.json"
if ($LASTEXITCODE -ne 0) { throw 'terraform show failed' }
```

既存の JSON があれば Terraform の2行は不要です。小規模な [サンプル入力](examples/plan.json) でも同じ生成コマンドを試せます。

## state から構成図を作る

```sh
planorama terraform.tfstate --format html -o state.html
terraform show -json terraform.tfstate | planorama - --format mermaid -o architecture.md
planorama plan.json --format mermaid --anonymize -o review.md
```

`--format mermaid` は GitHub の Markdown に貼り付けられるコードブロックを生成します。
state は [Terraform の JSON 出力](https://developer.hashicorp.com/terraform/internals/json-format) と生の state v4 に対応します。
各リソースは変更なしとして扱い、記録された依存先を一意に特定できた場合に線を描きます。
属性値や output 値は図に使いません。リソース名やインスタンスキーが機密の場合は `--anonymize` を指定してください。

## 変更をレビューする

Planorama のリポジトリ直下から、同梱の合成プランで試せます。使う CLI の `planorama --help` に `--view` と `--context-depth` があることを確認してください。

```sh
planorama examples/plan.json --view overview --format html -o overview.html
planorama examples/plan.json --view changes --context-depth 1 --format html -o review.html
planorama diff examples/azurerm/private-dns/before.json examples/azurerm/private-dns/after.json --format html -o comparison.html
```

1. `overview.html` でサービス別の件数を確認します。接続線は省略されるので、ネットワークの調査には `--view network`、権限関連の候補には `--view security`、依存関係には `--view dependency` を使います。
2. `review.html` の **Change review → Replace (1)** から `module.app.aws_instance.web[1]` を選びます。`changes` は変更箇所の周囲を既定で1段含めます。`--context-depth 0` にすると追加の近傍を省けます。選択後に **Direction** を **Both** にして **Explore impact** を押すと、依存先と依存元をたどれます。
3. `comparison.html` の **Snapshot differences** から `apps_blob` を選びます。右側の **After** に追加された Private DNS ゾーンと仮想ネットワークのリンクを確認できます。

単一の plan に記録された作成・削除などの予定と、2つの plan の構成差分は別の情報です。表示された依存関係だけで実際の通信可否や変更の影響は確定できません。[用途別表示の範囲](docs/filtering.md)と[ビューアーの操作](docs/viewer.md)も参照してください。

## よく使う設定

外部共有用の図は `planorama plan.json --anonymize -o anonymous.svg` で識別子を仮名化できます。HTML は `--format html` を追加します。元の plan JSON は匿名化されず、構成・型・接続関係は残ります。[対象と制限](docs/anonymization.md)を確認してください。

```sh
planorama plan.json --changed-only -o changes.svg
planorama plan.json --icon-mode service-name -o services.svg
planorama plan.json --no-omit-relationship-legend -o with-legend.svg
planorama plan.json --coverage-report coverage.md -o diagram.svg
planorama plan.json --diagnostics -o diagram.svg
```

[絞り込み](docs/filtering.md)では module の選択や特定リソース周辺への focus ができます。関係線の凡例は既定で非表示です。[凡例の設定](docs/relationships.md)で説明付き表示や操作色のみの表示に切り替えられます。[複数 plan](docs/multi-plan.md) は `--state ID=PATH` を使います。全オプションは `planorama --help` で確認してください。

繰り返し使う設定は [TOML ファイル](docs/configuration.md)にまとめられます。[サンプル](examples/planorama.toml)を保存した場合:

```sh
planorama plan.json --config planorama.toml --preset review -o review.html
```

設定の優先順位は「既定値 → ファイル共通設定 → プリセット → 明示的 CLI 指定」です。設定ファイルの自動探索は行いません。

## GitHub Actions

### 公開版で plan を描画する

Ubuntu ランナーでチェックアウト後、保存済み plan JSON を用意したジョブに次のステップを追加します。リポジトリ自身のチェックアウトでは `uses: ./` でも実行できます。

`ritz-p/planorama@v1` は 1 系の最新版を参照します。[導入例](#github-actions-quickstart)では [`action-v1.1.0`](https://github.com/ritz-p/planorama/blob/action-v1.1.0/action.yml) に固定しています。コミットを固定するには確認済みの 40 桁の SHA を使います。[タグ一覧](https://github.com/ritz-p/planorama/tags)と[配布手順](docs/releases.md#action-v1)で参照先を確認できます。

```yaml
- uses: ritz-p/planorama@v1
  id: diagram
  with:
    plan: plan.json
    format: html
    changed-only: 'true'
    anonymize: 'true'
    artifact-name: planorama-review
```

- Ubuntu で Bash と Node.js を使います。既定では rustup と Cargo で Action に含まれる CLI をビルドします。plan のパスはワークスペースを基準に解決します。
- Linux x64 では `binary-version: bundled` でビルドを省略できます。`action-v1.1.0` は [CLI v0.2.1](https://github.com/ritz-p/planorama/releases/tag/v0.2.1) を取得し、Action に固定した SHA-256 でアーカイブを検証します。この値は上書きできません。既定のソースビルドと同じく、HTML ビューアーで操作別の強調表示やダークモードを使えます。
- 手元の CLI を使うには `binary-path` に準備済み CLI の絶対パスまたはワークスペース相対パスを、`binary-sha256` に実行ファイルの SHA-256 を指定します。Linux x64 の[公式配布](docs/releases.md)を使う場合は、代わりに `binary-version`（例 `v0.2.1`）と配布アーカイブの `binary-sha256` を指定できます。こちらは curl と tar を使います。ハッシュは信頼できる場所で確認して固定し、PR 由来の値を使わないでください。不一致の場合は実行を停止します。
- `format` は `html`（既定）、`svg`、`mermaid` から選びます。`changed-only` の既定は `false` で、図のみに適用します。`before-plan` に比較元の JSON を指定すると、全体の構成差分も Markdown で生成します。出力パスは `steps.diagram.outputs.diagram` と `steps.diagram.outputs.comparison`（比較元なしの場合は空）です。
- `view` は `full`（既定）、`overview`、`network`、`security`、`dependency`、`changes` から選びます。変更と周囲2段を見るには `view: changes` と `context-depth: '2'` を併記します。深度は `0`〜`4294967295` の整数で、`changes` では既定で1、ほかのビューでは `changed-only: 'true'` が必要で既定で0です。操作件数と比較には入力全体を使います。
- `before-plan` と一緒に `comparison-html: 'true'` を指定すると、Markdown に加えてオフラインで開ける `comparison.html` を同じ artifact に保存します。パスは `steps.diagram.outputs.comparison-html`（既定では空）です。比較には両方の plan 全体を使い、図と同じ仮名化設定を適用します。
- `risk-analysis: 'true'` で、入力全体から DB 削除、置換、S3 の公開 ACL と Block Public Access の緩和、全世界向けの Security Group 受信ルール、IAM ポリシーのワイルドカード付き Allow を確認します。既定は無効です。`risk-report` 出力と artifact 内の `risk.md` には理由と `resource_changes` の添字（0 始まり）を記載し、サマリーと PR コメントには理由別件数だけを載せます。
- 同じ変更が複数の項目に該当することがあります。判定に必要な情報が機密指定・未確定の場合などは unknown に分類します。対象は一部のリソースと属性に限られ、実効権限や到達性は検証しません。DB 削除の対象には OCI、DigitalOcean、MongoDB Atlas などが含まれます。OCI の Security List、DigitalOcean の Firewall、Atlas の IP Access List では全世界向けの CIDR、OCI Object Storage と DigitalOcean Spaces では公開設定を調べます。
- `fail-on` は既定で `none` です。`critical`（DB 削除を伴う変更）、`high`（公開設定や権限緩和など）、`medium`（置換）のいずれかを指定するとリスク分析も有効になり、指定した重大度以上の検出時はレポートを保存した後にジョブを失敗させます。`unknown` 単独では失敗しません。
- `comment-on-pr: 'true'` で、同一リポジトリの `pull_request` から操作件数と実行結果へのリンクを投稿します。アップロード時は artifact へのリンクも載せます。既定は無効です。ジョブの `permissions` に `contents: read` と `pull-requests: write` を設定してください。フォーク・Dependabot・古いコミットは対象外で、API が 403 を返した場合は警告して投稿を省略します。
- 再実行ではワークフロー、ジョブ、artifact 名が同じ bot コメントを更新します。複数のレポートには別の名前を付け、同じ PR の同じレポートを並行実行しないようにしてください。コメントには plan の識別子・属性値や差分本文を含めません。
- 既定では plan 全体の操作件数と任意の比較結果をジョブサマリーに追記し、図と比較結果を artifact に保存します。リスク分析や SARIF を有効にした場合はそのレポートも含みます。`summary: 'false'` と `upload-artifact: 'false'` で個別に停止できます。複数回使う場合は異なる artifact 名を指定してください。
- 仮名化は既定で有効です。構成や接続関係は残ります。出力の閲覧範囲を確認し、機密情報を扱うジョブで未検証のコードを実行しないでください。

### Action v1.1.0 で追加された機能

`state`、`before-state`、Mermaid、`binary-version: bundled`、`fail-scope`、`risk-exclusions`、SARIF は `action-v1.1.0` から利用できます。以下の例はこの版に固定しています。

#### state と Mermaid を使う

```yaml
- uses: ritz-p/planorama@action-v1.1.0
  with:
    state: current.tfstate
    before-state: previous.tfstate
    binary-version: bundled
    format: mermaid
    anonymize: 'true'
```

`plan` または `state` の片方を指定します。比較元も `before-plan` または `before-state` を指定できます。
state の集計では管理対象、データソース、置換前のインスタンスを分けます。
state と Mermaid には CLI v0.2.0 以降が必要です。上の例は Linux x64 向けです。ソースからビルドする場合は `binary-version` を省略します。
`before-state` でも差分の Markdown（`comparison`）を生成し、`comparison-html: 'true'` で HTML（`comparison-html`）も追加できます。
state の図では `changed-only: 'true'` と `view: changes` を使えません。`format: mermaid` と `view: overview` は併用できません。

Mermaid の出力は `diagram.md` です。匿名化が有効な場合に限り、48,000 バイト以内の図を
Job Summary と、有効にした PR コメントに掲載します。匿名化しても構成とリソース種別は見えます。
共有範囲を確認し、必要なら `summary`、`comment-on-pr`、`upload-artifact` を無効にしてください。

#### リスク判定の詳細設定

単一の plan でリスクを判定できます。`fail-scope: new` には `before-plan` が必要です。現在の入力または比較元が state の場合、リスク判定は使えません。

- `before-plan` とリスク分析を併用すると、同じアドレス・deposed・型・プロバイダ・ルールの既存の検出と、新しい検出を区別します。公開ポートの追加など検出の内容が変わる場合も新規として扱います。`fail-scope: new` と `fail-on` の併用で新規だけを判定します。既定は `all` です。
- `risk-exclusions: risk.toml` で理由付き除外を設定できます。`[[exclude]]` ごとに `reason` と、`address`（完全一致）、`rule` の片方または両方を指定します。両方なら AND 条件です。ルールは `database`, `replacement`, `acl`, `block`, `ingress`, `wildcard`, `unknown`。各行に単一の引用符付き文字列を置く TOML のサブセットです。レビュー済みの設定を使用してください。除外した検出は判定・SARIF から外し、件数だけを報告します。

```toml
[[exclude]]
address = "aws_s3_bucket.website"
rule = "acl"
reason = "公開サイト用の承認済みバケット"
```

`sarif: 'true'` で SARIF 2.1.0 を出力します。workspace 内の plan ファイルの相対パスと変更位置を含みます。属性値やアドレスは含みません。生成された plan の行を参照するため HCL の行とは一致しません。アップロードする場合は [Code Scanning の要件](https://docs.github.com/en/code-security/reference/code-scanning/sarif-files/sarif-support) を確認し、ジョブに `security-events: write` を許可してください。

```yaml
- uses: ritz-p/planorama@action-v1.1.0
  id: review
  with:
    plan: plan.json
    before-plan: before.json
    fail-on: high
    fail-scope: new
    sarif: 'true'
    binary-version: bundled
- uses: github/codeql-action/upload-sarif@v4
  if: ${{ !cancelled() && steps.review.outputs.sarif != '' }}
  with:
    sarif_file: ${{ steps.review.outputs.sarif }}
```

## 重要な制限

- 入力は `terraform show -json` の plan・state、または生の state v4 です。`terraform plan -json` のイベントストリーム、バイナリ plan は対象外です。
- plan・JSON には機密値が含まれ得ます。実環境の plan/state をコミットしないでください。通常の図にはリソース識別子と許可リストにある Organizations policy type の分類ラベルが残り、SVG の Route には検証済みの宛先定数を表示する場合があります。HTML では宛先定数を省略します。[入力と機密情報](docs/provider-evidence.md#privacy-and-validation)、[Route の表示範囲](docs/routes.md)を確認してください。
- JSON 単独では AWS account は unknown です。任意の `--provider-plan` は、同じ保存済み plan、作成時と同じ Terraform と、検証済みの組合せに一致する初期化済み hashicorp/aws スキーマを必要とします。動的・未解決の構成は unknown のままです。[provider evidence の条件](docs/provider-evidence.md)を参照してください。
- JSON 読み込み、resource region override、provider evidence は検証済み範囲が異なります。[Terraform / AWS Provider 互換性 matrix](docs/terraform-compatibility.md)で実 plan の比較対象と制限を確認できます。
- 図は解決できた構成上の関係を表します。Terraform の厳密な実行順序やネットワーク到達性、交差・重なりのない最適配置は保証しません。未解決の理由は `--diagnostics` で確認できます。

## 詳細文書・開発

| 内容 | 文書 |
| --- | --- |
| 表示の読み方と AWS の対応範囲 | [関係線・凡例](docs/relationships.md)、[AWS の分類と包含](docs/aws.md)、[論理コンポーネント](docs/components.md)、[Route](docs/routes.md) |
| 操作・変更・検査結果 | [import・移動・置換・drift](docs/operations.md)、[Terraform checks](docs/operations.md#terraform-check-results) |
| 生成設定と選択 | [設定ファイル](docs/configuration.md)、[module 一覧・絞り込み](docs/filtering.md)、[複数 plan](docs/multi-plan.md)、[outputs](docs/multi-plan.md#output-provenance) |
| Cloudflare の対応範囲 | [契約・サンプル・検証と再現手順](docs/cloudflare.md) |
| 入力の identity・account/region の根拠 | [Models](docs/models.md)、[provider evidence](docs/provider-evidence.md) |
| HTML と診断 | [ビューアー操作](docs/viewer.md)、[coverage report](docs/coverage.md)、[layout diagnostics](docs/layout-diagnostics.md) |
| リソース対応・サービスラベル・出典 | [型ごとの対応確認](docs/resource-support.md)、[サービスラベルと旧設定からの移行](docs/icons.md) |
| 開発・設計・性能計測 | [CONTRIBUTING](CONTRIBUTING.md)、[Architecture](docs/architecture.md)、[Routing](docs/routing.md)、[Benchmarks](docs/benchmarks.md) |
| CI・配布 | [CI 運用](docs/ci.md)、[リリース手順](docs/releases.md) |
| 文書の正本・参照範囲 | [文書案内](docs/README.md) |
