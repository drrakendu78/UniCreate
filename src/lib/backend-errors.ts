import { currentLanguage, useSettingsStore } from "@/stores/settings-store";
import type { AppLanguage } from "@/lib/types";

/**
 * Error messages of the Rust commands and of the updater, which are written in English.
 * `{}` stands for a variable part, `{0}`, `{1}`… put it in the translation. Languages without
 * a table, and messages that are not listed, are shown in English.
 */
const translated: Partial<Record<AppLanguage, Record<string, string>>> = {
  ja: {
    // Network and GitHub
    "Request failed: {}": "通信に失敗しました: {0}",
    "Parse error: {}": "応答を読み取れませんでした: {0}",
    "GitHub API error (HTTP {})": "GitHub API でエラーが発生しました (HTTP {0})",
    "GitHub API rate limit exceeded. Please sign in with GitHub to increase the limit.":
      "GitHub API の利用回数の上限に達しました。GitHub でサインインすると上限が増えます。",
    "GitHub search failed (HTTP {})": "GitHub の検索に失敗しました (HTTP {0})",
    "GitHub device flow returned HTTP {}": "GitHub のサインインを開始できませんでした (HTTP {0})",
    "Not a GitHub URL": "GitHub の URL ではありません",
    "Invalid release tag": "リリースのタグが正しくありません",
    "Missing token": "トークンがありません",
    "Invalid token (HTTP {})": "トークンが無効です (HTTP {0})",
    "The code has expired. Please try again.": "コードの有効期限が切れました。もう一度お試しください。",
    "Access was denied by the user.": "アクセスが許可されませんでした。",
    "Unexpected authentication error. Please try again.":
      "認証中に予期しないエラーが発生しました。もう一度お試しください。",
    "Unexpected response from GitHub": "GitHub から予期しない応答が返されました",
    "Too many PR URLs (max 20)": "PR の URL が多すぎます (20 個まで)",

    // Published packages
    "Package '{}' not found in winget-pkgs": "パッケージ '{0}' は winget-pkgs に見つかりませんでした",
    "Version '{}' not found for '{}'": "'{1}' のバージョン '{0}' が見つかりませんでした",
    "No versions found": "バージョンが見つかりませんでした",
    "No locale file found": "ロケールのファイルが見つかりませんでした",
    "Locale YAML parse error: {}": "ロケールの YAML を読み取れませんでした: {0}",
    "Version YAML parse error: {}": "バージョンの YAML を読み取れませんでした: {0}",
    "Installer YAML parse error: {}": "インストーラーの YAML を読み取れませんでした: {0}",
    "YAML file too large (max 512 KB)": "YAML ファイルが大きすぎます (512 KB まで)",
    "Empty file": "ファイルが空です",

    // Package identifier and version
    "Invalid package identifier format (expected Publisher.Package)":
      "パッケージ識別子の形式が正しくありません (Publisher.Package の形式で入力してください)",
    "Invalid package identifier format": "パッケージ識別子の形式が正しくありません",
    "Invalid package identifier: contains forbidden characters": "パッケージ識別子に使用できない文字が含まれています",
    "Package identifier contains invalid characters": "パッケージ識別子に使用できない文字が含まれています",
    "Package identifier must be between 1 and 128 characters": "パッケージ識別子は 1 ～ 128 文字で入力してください",
    "Package identifier must have at least Publisher.Package format":
      "パッケージ識別子は Publisher.Package の形式で入力してください",
    "Version must be between 1 and 64 characters": "バージョンは 1 ～ 64 文字で入力してください",
    "Version contains invalid characters": "バージョンに使用できない文字が含まれています",
    "Invalid version format": "バージョンの形式が正しくありません",

    // Installers
    "Invalid URL": "URL が正しくありません",
    "Only HTTPS URLs are allowed": "使用できるのは HTTPS の URL だけです",
    "Downloads from private/internal networks are not allowed": "社内やローカルのネットワークからはダウンロードできません",
    "Redirect to non-HTTPS URL is not allowed": "HTTPS ではない URL に転送されたため、中止しました",
    "Redirect to private/internal network is not allowed":
      "社内やローカルのネットワークに転送されたため、中止しました",
    "Client error: {}": "通信の準備に失敗しました: {0}",
    "Download failed: {}": "ダウンロードに失敗しました: {0}",
    "HTTP error: {}": "ダウンロードに失敗しました (HTTP {0})",
    "Stream error: {}": "ダウンロードが中断されました: {0}",
    "Write error: {}": "ファイルに書き込めませんでした: {0}",
    "Read error: {}": "ファイルを読み取れませんでした: {0}",
    "Temp file error: {}": "一時ファイルを作成できませんでした: {0}",
    "Analysis failed: {}": "解析に失敗しました: {0}",
    "The URL leads to a web page, not to an installer":
      "この URL はウェブページです。インストーラーを直接ダウンロードする URL を入力してください。",
    "The URL now leads to another file than the selected one":
      "この URL のファイルは、選択したローカルファイルと異なります。サイズが一致しません。",
    "File too large (max 2 GB)": "ファイルが大きすぎます (2 GB まで)",
    "File not found or inaccessible": "ファイルが見つからないか、開くことができません",
    "Unsupported file type. Only installer files ({}) are allowed.":
      "この種類のファイルには対応していません。使用できるのはインストーラー ({0}) だけです。",
    "Cannot open: {}": "ファイルを開けませんでした: {0}",
    "Task failed: {}": "処理に失敗しました: {0}",

    // Saving and submitting manifests
    "Too many YAML files (max 10)": "YAML ファイルが多すぎます (10 個まで)",
    "YAML file content too large (max 512 KB)": "YAML ファイルの内容が大きすぎます (512 KB まで)",
    "Cannot find desktop directory": "デスクトップのフォルダーが見つかりません",
    "Cannot create directory: {}": "フォルダーを作成できませんでした: {0}",
    "Cannot write file: {}": "ファイルに書き込めませんでした: {0}",
    "Invalid file name: {}": "ファイル名が正しくありません: {0}",
    "The checklist is not complete": "チェックリストにチェックの付いていない項目があります",
    "There is no manifest to check": "検証するマニフェストがありません",
    "winget validate failed: {}": "winget validate の検証に通りませんでした: {0}",
    "The manifest does not use the current schema": "マニフェストのスキーマのバージョンが 1.28.0 ではありません",
    "There already is an open pull request for this version: {}":
      "このバージョンのオープンなプルリクエストがすでにあります: {0}",
    "winget was not found. Install \"App Installer\" from the Microsoft Store.":
      "winget が見つかりません。Microsoft Store から「アプリ インストーラー」をインストールしてください。",
    "Cannot start winget: {}": "winget を起動できませんでした: {0}",
    "winget did not answer": "winget から応答がありませんでした",
    "winget may not install local manifests on this computer. Run this command once as administrator: {}":
      "この PC では、winget によるローカルのマニフェストからのインストールが許可されていません。次のコマンドを管理者として 1 回実行してください: {0}",
    "The installation did not succeed (winget error {})": "インストールに失敗しました (winget のエラー {0})",
    "The installation was interrupted": "インストールが中断されました",
    "Fork failed: {}": "winget-pkgs をフォークできませんでした: {0}",
    "Get ref failed: {}": "winget-pkgs の最新の状態を取得できませんでした: {0}",
    "Blob create failed: {}": "ファイルを GitHub に送信できませんでした: {0}",
    "Tree create failed: {}": "ファイルを GitHub に送信できませんでした: {0}",
    "Commit create failed: {}": "コミットを作成できませんでした: {0}",
    "Branch create failed: {}": "ブランチを作成できませんでした: {0}",
    "PR create failed: {}": "プルリクエストを作成できませんでした: {0}",

    // Stored session
    "Keyring error: {}": "資格情報ストアを使用できません: {0}",
    "Cannot store token: {}": "トークンを保存できませんでした: {0}",
    "Cannot get token: {}": "トークンを読み取れませんでした: {0}",
    "Cannot clear token: {}": "トークンを削除できませんでした: {0}",

    // Updating UniCreate
    "Missing update download URL": "更新のダウンロード URL がありません",
    "Update URL must use https://": "更新の URL は https:// で始まる必要があります",
    "Invalid update file name": "更新のファイル名が正しくありません",
    "Updater not found. Please reinstall the application.":
      "更新プログラムが見つかりません。アプリをインストールし直してください。",
    "Cannot start updater: {}": "更新プログラムを起動できませんでした: {0}",
    "Update requires administrator privileges. Please restart UniCreate as administrator and try again.":
      "更新には管理者権限が必要です。UniCreate を管理者として起動し直してから、もう一度お試しください。",
    "Microsoft Store apps cannot be elevated to administrator.":
      "Microsoft Store 版のアプリは管理者として実行できません。",
    "Failed to restart as administrator: {}. Try running the app as admin manually.":
      "{0}。アプリを右クリックし、「管理者として実行」を選んでください。",
    "Invalid download URL": "ダウンロード URL が正しくありません",
    "Download URL must use HTTPS": "ダウンロード URL は HTTPS である必要があります",
    "Download URL must point to a GitHub domain": "ダウンロード URL は GitHub のものである必要があります",
    "Redirect to untrusted domain is not allowed": "信頼できないサイトに転送されたため、中止しました",
    "Cannot start the download: {}": "ダウンロードを開始できませんでした: {0}",
    "Download returned status {}": "ダウンロードに失敗しました (HTTP {0})",
    "Download stream error: {}": "ダウンロードが中断されました: {0}",
    "Download too large (max 2 GB)": "ダウンロードするファイルが大きすぎます (2 GB まで)",
    "Cannot create temp dir: {}": "一時フォルダーを作成できませんでした: {0}",
    "Cannot create file: {}": "ファイルを作成できませんでした: {0}",
    "Cannot read installer: {}": "インストーラーを読み取れませんでした: {0}",
    "Unsupported installer type": "対応していない種類のインストーラーです",
    "The downloaded file is not an MSI package": "ダウンロードしたファイルは MSI パッケージではありません",
    "The downloaded file is not a Windows program": "ダウンロードしたファイルは Windows のプログラムではありません",
    "UniCreate (process {}) did not close": "UniCreate (プロセス {0}) が終了しませんでした",
    "UniCreate is still running (process {})": "UniCreate がまだ実行中です (プロセス {0})",
    "Failed to run installer: {}": "インストーラーを起動できませんでした: {0}",
    "Installer error: {}": "インストーラーでエラーが発生しました: {0}",
    "Installer exited with code {}": "インストーラーがエラーで終了しました (コード {0})",
    "Installer was terminated": "インストーラーが途中で終了しました",
  },
};

function pattern(template: string): RegExp {
  const parts = template.split("{}").map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return new RegExp(`^${parts.join("(.*)")}$`, "s");
}

export function translateError(message: string, lang: AppLanguage): string {
  const messages = translated[lang];
  if (!messages) return message;
  if (messages[message]) return messages[message];
  for (const [template, text] of Object.entries(messages)) {
    const match = template.includes("{}") && message.match(pattern(template));
    if (match) return text.replace(/\{(\d)\}/g, (_, index) => match[Number(index) + 1] ?? "");
  }
  return message;
}

/** Message of a failed command in the current language. */
export function errorText(error: unknown): string {
  return translateError(String(error), currentLanguage(useSettingsStore.getState()));
}
