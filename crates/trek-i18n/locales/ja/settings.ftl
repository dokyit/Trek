# 設定：ナビゲーション、各ページの名前と説明、「一般」ページ。

## ナビゲーション

settings-title = 設定
settings-open-tooltip = 設定（⌘,）
settings-back = スレッドに戻る
settings-palette-page = 設定：{ $page }
settings-open-page = { $page }を開く
settings-group-project = プロジェクト
settings-group-app = アプリ
settings-group-agents = エージェント
settings-group-your-data = データ
settings-group-trek = Trek

settings-page-project = プロジェクト
settings-page-get-set-up = セットアップ
settings-page-general = 一般
settings-page-appearance = 外観
settings-page-notifications = 通知
settings-page-shortcuts = キーボードショートカット
settings-page-snapshots = アプリのスナップショット
settings-page-plugins = プラグイン
settings-page-agents = エージェントとサブスクリプション
settings-page-models = モデル
settings-page-permissions = アクセス許可
settings-page-skills = スキル
settings-page-connections = 接続
settings-page-tools = ツール
settings-page-passwords = パスワードとキー
settings-page-mobile = スマートフォンとマシン
settings-page-import = スレッドの読み込み
settings-page-updates = アップデート
settings-page-privacy = プライバシー
settings-page-about = 情報

## 各ページの名前の下の説明

settings-blurb-get-set-up = Trekのセットアップで残っている項目です。順番は自由で、どれもスレッドを始めるのに必須ではありません。
settings-blurb-general = 新しいスレッドの初期設定と、エージェントの作業中に入力欄がどう動くかを設定します。
settings-blurb-appearance = テーマ、文字サイズ、背景アート、モーション。
settings-blurb-notifications = エージェントが完了したときや判断が必要なときに、Trekがどう知らせるかを設定します。
settings-blurb-shortcuts = Trekのすべてのキーボードショートカット。どれも自由に変更できます。
settings-blurb-snapshots = 入力欄の+メニューや⌘⇧Sで添付するスクリーンショット。
settings-blurb-plugins = 見た目、コンパニオン、サウンド、画面を自分好みに。あなただけのTrekに。
settings-blurb-agents = Trekは各ベンダーのエージェントを、すでにお使いのログインで実行するので、サブスクリプションがそのまま使えます。Trekがその認証情報を読み取ったり保存したりすることはありません。
settings-blurb-models = エージェントのサブスクリプション以外のモデルです。APIキーによる従量課金か、{ -this-computer }で無料で動かせます。
settings-blurb-permissions = 各エージェントが確認なしにどこまで操作できるかを設定します。
settings-blurb-skills = エージェントが必要に応じて読み込む指示です。スキルをオフにするとどのエージェントからも見えなくなり、オンにすると元に戻ります。
settings-blurb-connections = エージェントが使えるほかのアプリです。ここでオンにしたものは、新しいスレッドすべてに渡されます。
settings-blurb-tools = { -os.kind ->
    [mac] Trek自身がエージェントに提供するツール：コンピュータ操作、iOSシミュレータ、ブラウザ、動画、サブエージェント。
    [windows] Trek自身がエージェントに提供するツール：コンピュータ操作、ブラウザ、動画、サブエージェント。
   *[other] Trek自身がエージェントに提供するツール：ブラウザ、動画、サブエージェント。
}
settings-blurb-passwords = パスワードとキーの保管場所です。エージェントが使うのは、あなたが許可したときだけです。
settings-blurb-mobile = スマートフォンからスレッドを続けられます。各エージェントの作業を確認し、承認や質問に答え、作業を指示したり始めたりできます。エージェントは{ -this-computer }で動き続けます。
settings-blurb-import = Trekは、ほかのエージェントが{ -this-computer }に保存しているスレッドを読み取るだけで、変更はしません。ここで閲覧して続きを進められます。
settings-blurb-updates = Trekは署名済みのアップデートを確認してバックグラウンドで準備し、再起動または終了するときにインストールします。
settings-blurb-updates-by-hand = 新しいバージョンが出るとTrekがお知らせします。ダウンロードとインストールはご自身で行ってください。
settings-blurb-privacy = Trekが開発者と共有するもの（許可した場合のみ）と、決してしないこと。

## 一般

settings-general-language = 言語
settings-general-language-note = Trekの表示言語です。エージェントは、あなたが書いた言語で返答します。
settings-general-language-system = システムと同じ
settings-general-language-system-is = システムと同じ（{ $language }）

settings-general-agent = エージェント
settings-general-agent-note = 新しいスレッドはこのエージェントで始まります。インストール済みのほかのエージェントにも、入力欄からワンクリックで切り替えられます。
settings-general-agent-last = 最後に選択したもの
settings-general-agent-last-note = 新しいスレッドは、入力欄で最後に選択したエージェント、アカウント、モデル、推論の強さで始まります。
settings-general-model = モデル
settings-general-model-note = エージェントの推奨に従うなら、エージェントのデフォルトのままにしてください。
settings-general-model-default = エージェントのデフォルト
settings-general-effort = 推論の強さ
settings-general-effort-note = 強くするほど回答前によく考えますが、プランの使用量も増えます。
settings-general-recap = エージェントにまとめを求める
settings-general-recap-note = 変更を加えたエージェントは、最後の回答の冒頭に、完了したこと、残っていること、気づいたことを書きます。これから始まるセッションに適用されます。
settings-general-artifacts = インタラクティブなアーティファクト
settings-general-artifacts-note = エージェントはライブHTML（3Dモデル、シミュレーション、タブ付きレポートなど）で回答でき、回答内のサンドボックス化されたWebビューで動きます。ページはcdnjsとGoogle Fontsからライブラリを読み込みます。ほかのサイトから読み込む前には、そのカードで確認されます。オフにすると、エージェントには伝えられず、そうしたブロックはコードとして表示されます。これから始まるセッションに適用されます。
settings-general-artifact-sites = ページが読み込めるサイト
settings-general-artifact-sites-note = ページのカードで「常に許可」を選んだサイトです。エージェントが作るどのページも、確認なしにここから読み込めます。
settings-remove = 削除

effort-off = オフ
effort-minimal = 最小
effort-low = 低
effort-medium = 中
effort-high = 高
effort-xhigh = 非常に高い
effort-max = 最大

settings-general-composer = 入力欄
settings-general-send-with = 送信キー
settings-general-send-with-return = ↩で送信、⇧↩で改行します。
settings-general-send-with-command = ↩で改行、⌘↩で送信します。
settings-general-send-return = ↩ Return
settings-general-send-command = ⌘↩ Command-Return
settings-general-send-enter = Enter
settings-general-send-ctrl-enter = Ctrl+Enter
settings-general-follow-up = エージェントの作業中に送るメッセージ
settings-general-follow-up-note = 「途中で指示」は、エージェントの次のステップでメッセージを差し込みます。「キュー」は、ターンが終わるまで保留します。⌥↩で、もう一方の方法で送信します。
settings-general-steer = 途中で指示
settings-general-queue = キュー
settings-general-voice-send = 音声で送信
settings-general-voice-send-note = 音声入力したメッセージの最後に「send it」と言うと、送信されます。オフにすると、その言葉はメッセージに残り、送信は自分で行います。
settings-general-predict = 入力中の文字を予測
settings-general-predict-what = 入力中の単語の続きを、入力欄にグレーの文字で表示します。当たりそうなときだけ表示されます。Tabまたは{ $word }で確定、Escで消えます。
settings-general-predict-on-device = Appleのオンデバイスモデルが生成するので、{ -this-computer }の外には何も出ず、費用もかかりません。
settings-general-predict-local = { $model }が生成し、{ -this-computer }上の{ $server }が提供するので、外には何も出ません。
settings-general-predict-remote = { $model }が生成し、{ $at }の{ $server }が提供します。これは{ -this-computer }ではありません。オンにすると、スレッドの直近のメッセージと入力した内容が{ $at }に送信されます。
settings-general-predict-none = { -this-computer }上のモデルだけが生成しますが、まだ使えるモデルがありません。{ $why }
settings-general-compact = Claudeのコンテキストの圧縮を始めるトークン数
settings-general-compact-note = Claudeモデルは、会話がこのトークン数に近づくと要約します（1Mコンテキストのモデルでも）。オフにするとエージェントに任せます。Claude Codeで自分で設定したウィンドウが優先されます。新しいセッションに適用されます。
settings-off = オフ
settings-general-usage-limit = 使用量の上限に達したとき
settings-general-usage-limit-ask = スレッドは一時停止し、上限がリセットされると、プロンプトの上のバーで再開するか尋ねます。
settings-general-usage-limit-resume = スレッドは一時停止し、上限のリセットから1分後に自動で再開します。
settings-general-usage-limit-ask-option = 確認する
settings-general-usage-limit-resume-option = リセット時に自動で再開
settings-general-wrap-up = 使用量の上限の前に区切りをつける
settings-general-wrap-up-note = 作業中のエージェントの上限がほぼ尽きると、Trekは編集が途中で切れないよう、今の編集を終えて残りを伝えるよう頼みます。その後、スレッドはリセットまで一時停止します。使用量を報告するエージェント（Claude Code、Codex、Devin）が対象です。
settings-general-resume = 中断されたスレッドを起動時に再開
settings-general-resume-note = ターンの途中でTrekが終了またはクラッシュすると、次の起動時にそのスレッドを再開するよう提案します。オンにすると自動で再開します。あなたの返答を待っているスレッドは待ったまま、停止したスレッドは停止したままです。
settings-general-resume-message = 再開時のメッセージ
settings-general-resume-message-note = 再開したスレッドに送るメッセージです。スレッドの「再開」からは、送る前に編集もできます。
settings-general-usage-card = 使用量カードの表示
settings-general-usage-card-note = サイドバーの使用量カードに表示するプロバイダ（一度に3つまで）。「自動」では、使用量がある最初の3つを表示します。カードの…ボタンからも選べます。
settings-general-usage-automatic = 自動
settings-general-usage-automatic-with = 自動 · { $names }
settings-general-usage-none = なし
settings-general-usage-up-to-three = 一度に3つまで
settings-general-usage-up-to-three-full = 一度に3つまで — 先に1つ外してください
settings-general-dictation-language = 音声入力の言語
settings-general-dictation-language-note = 話す言語です。「自動検出」は最初の言葉から言語を判断します。言語を選んでおくほうが確実です。
settings-general-dictation-language-note-apple = 話す言語です。Appleの音声認識は、一度に1つの言語だけを聞き取ります。
settings-general-dictation-language-note-windows = 話す言語です。Windowsの音声認識は、一度に1つの言語だけを聞き取ります。
settings-general-dictation-detect = 自動検出
settings-general-dictation = 音声入力
settings-general-dictation-downloading-note = { -this-computer }上の{ $model }で音声をテキストにします。音声モデルをダウンロード中です：{ $progress }。
settings-general-dictation-on-disk-note = { -this-computer }上の{ $model }で音声をテキストにするので、話した内容は外に出ません。音声モデルは{ $size }を使います。削除した場合は、次にマイクをクリックしたときに確認したうえで再びダウンロードされます。
settings-general-dictation-not-downloaded-note = { -this-computer }上の{ $model }で音声をテキストにするので、話した内容は外に出ません。音声モデル（{ $size }）は、最初にマイクをクリックしたときに確認したうえでダウンロードされます。
settings-general-dictation-downloading = ダウンロード中
settings-general-dictation-not-downloaded = 未ダウンロード

settings-general-inbox = 受信箱
settings-general-auto-title = スレッドに自動で名前を付ける
settings-general-auto-title-note = 最初の回答の後、小さく高速なモデルがClaude Codeのログインを使って短いタイトルを付けます。オフにすると、最初のメッセージの冒頭がタイトルになります。
settings-general-settle = 完了したスレッドを片付ける
settings-general-settle-note = 既読のスレッドは、この期間が過ぎると受信箱から外れます。あなたを待っているスレッドが自動で片付くことはありません。
settings-general-settle-never = しない
settings-general-settle-days = { $days }日
settings-general-settle-week = 1週間
settings-general-settle-on-merge = 作業がマージされたらスレッドを片付ける
settings-general-settle-on-merge-note = ブランチにコミットしたスレッドは、そのブランチがデフォルトブランチにマージされると片付きます（ローカルでもoriginでも）。Gitツールでワークツリーをマージしたときも同じです。

settings-general-terminal = ターミナル
settings-general-open-links = リンクを開く場所
settings-general-open-links-ask = ターミナルのリンクは⌘-クリックで開きます。最初の1回だけ、開く場所を尋ねます。
settings-general-open-links-built-in = ターミナルのリンクを⌘-クリックすると、チャットの横のブラウザツールで開きます。
settings-general-open-links-default = ターミナルのリンクを⌘-クリックすると、デフォルトのブラウザで開きます。
settings-general-open-links-ask-option = 確認する
settings-general-open-links-built-in-option = 内蔵ブラウザ
settings-general-open-links-default-option = デフォルトのブラウザ

settings-general-system = システム
settings-general-keep-awake = エージェントの作業中は{ -the-computer }をスリープさせない
settings-general-keep-awake-note = 実行中のターンがすべて終わるまでスリープを防ぎます。エージェントが実行したままにしたビルドやテストは、最長4時間まで対象です。ディスプレイはスリープできます。
settings-general-stay-in-tray = ウインドウを閉じてもTrekをトレイに残す
settings-general-stay-in-tray-note = { -os.kind ->
    [linux] エージェントは作業を続け、バナーも届きます。トレイアイコンかTrekを開くと、ウインドウが戻ります。オフのとき、またはデスクトップにトレイがないときは、閉じると、作業がすべて終わった時点でTrekが終了します。
   *[other] エージェントは作業を続け、バナーも届きます。トレイアイコンかTrekを開くと、ウインドウが戻ります。オフのときは、閉じると、作業がすべて終わった時点でTrekが終了します。
}
settings-general-stay-in-tray-needs-icon = 「通知」で{ -tray-icon }をオンにする必要があります。
settings-general-setup = セットアップ
settings-general-setup-note = エージェント、キー、アクセス許可、スマートフォンを好きな順番で設定できます。何もリセットされません。
settings-general-setup-again = もう一度セットアップする
settings-general-delete-all = Trekのデータをすべて削除
settings-general-delete-all-note = スレッド、設定、メモ、キー、ペアリング、ログなど、Trekがこのコンピュータに保存しているものをすべて削除し、Trekを終了します。プロジェクトとそのファイルは残ります。削除する前に、消えるものと残るものを一覧で示します。
settings-general-delete-all-button = Trekのデータをすべて削除…

## 予測がオフの理由（一般 › 入力中の文字を予測）

predict-why-looking = Appleのオンデバイスモデルを探しています。
predict-why-off = Apple Intelligenceがオフです。システム設定 › Apple IntelligenceとSiriでオンにしてください。
predict-why-downloading = Appleのオンデバイスモデルをまだダウンロード中です。完了すると予測が始まります。
predict-why-ineligible = このMacではAppleのオンデバイスモデルを実行できません。
predict-why-old = Appleのオンデバイスモデルには、macOS 26以降が必要です。
predict-why-unavailable = Appleのオンデバイスモデルを利用できません。
predict-why-or-a-server = { $why }モデルサーバーでも使えます。Ollama、LM Studio、llama.cppのいずれかを起動してから、これをオンにしてください。
predict-why-a-server = 使うには、Ollama、LM Studio、llama.cppのいずれかを起動してから、これをオンにしてください。
