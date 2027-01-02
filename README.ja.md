<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

Linux のための、PDF と電子書籍のネイティブリーダーです。**PDF、EPUB、MOBI / AZW3、FB2、Word（DOCX）、ODT、HTML、Markdown、TXT、CBZ / CBT コミック**を開けます。アカウントは不要です。画面は **Native Shell（NSH）と TSX** で作られ、Qt、Electron、WebView は使っていません。

![ホーム：読書中の本と進み具合、読書の目標、最近追加した本](docs/img/ja/home.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/img/ja/read-sepia.webp" alt="セピアの紙で開いた本の見開き"><br>本の紙の色が、ウィンドウの端まで広がる</td>
    <td width="50%"><img src="docs/img/ja/read-dark.webp" alt="夜の色で開いた本の見開き"><br>同じページを夜の色で</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/ja/player.webp" alt="読み上げのプレーヤー。表紙と一文ずつの本文"><br>一文ずつ追える読み上げ</td>
    <td width="50%"><img src="docs/img/ja/columns.webp" alt="サイドバーに目次を表示した二段組の PDF"><br>二段組の PDF とその目次</td>
  </tr>
</table>

## 主な機能

- **ページに組まれた電子書籍**：書体、文字の大きさと太さ、行間、余白を、すべての本または一冊だけに設定できます。PDF と同じように検索、選択、ハイライトができます。
- **ホームと本棚**：読書中の本、読書の目標、表紙、検索、お気に入り、リスト、OPDS カタログ。
- **読み上げ**：文ごとの表示、章の移動、速度、スリープタイマー。声はシステムのもの、自分のコンピューターで動くオープンソースのもの、または自分の API キーで MiniMax、ElevenLabs、Azure、CosyVoice など。
- **論文向け**：一段ずつの表示、引用や図のプレビュー、二か所の並列表示、SyncTeX による LaTeX への移動。
- **メモ**：ハイライト、下線、手書き、付箋。Markdown、HTML、CSV、テキストに書き出せます。元のファイルは変わりません。
- **手を触れずにページをめくる**：カメラの前で二度つまみます。認識はすべて手元のコンピューターで行います。
- **本の知識グラフ**（`k`）：自分で接続した言語モデル（Ollama なら手元で動作）が章ごとに読み、人物、場所、出来事、物とその関係を一覧にします。どの項目も本文の引用で確かめられ、その箇所へ移動できます。
- **そのほか**：タブ、コマンドパレット（Ctrl+K）、オフライン辞書、フォーム入力、印刷、読書の統計、バックアップと同期、14 のテーマ、19 の表示言語。

## 必要なもの

現在の対象は **Linux** です。x86-64 用の PDFium と ONNX Runtime はリポジトリに含まれています。

- [Native Shell (NSH)](https://github.com/longbridge/nsh)
- Rust と Cargo、C++20 対応コンパイラー、CMake 3.25 以降
- GTK4 と SDL3
- カメラ（ジェスチャーを使う場合のみ）

## ビルドとインストール

すぐに使えるパッケージはまだありません。リポジトリのルートで次を実行します。

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
nsh package nsh-app --target linux --icon share/ultrareader.svg
bin/install
```

`~/.local` 以下にインストールされます。その後 `ultrareader path/to/book.epub` を実行するか、アプリの一覧から **UltraReader** を開きます。

## プライバシー

本、PDF、カメラの映像は手元で処理され、アップロードされません。クラウドの声やモデルを選んだときだけ、読み上げる文や読ませる章がそのサービスに送られます。DRM 付きの本は開けません。

## ライセンス

[MIT License](LICENSE)。第三者の部品とモデルは、それぞれのライセンスに従います。[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) をご覧ください。

テスト、すべてのショートカット、ジェスチャー、プロジェクトの構成は[英語版の README](README.md) にあります。この文書は機械翻訳です。間違いを見つけたら、ぜひお知らせください。
