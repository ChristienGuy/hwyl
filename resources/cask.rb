cask "hwyl" do
  version "__VERSION__"
  sha256 "__SHA256__"

  url "https://github.com/__TAP_REPO__/releases/download/v#{version}/__APP_NAME__-#{version}.dmg"
  name "__APP_NAME__"
  desc "Move windows with the keyboard, using Caps Lock as a Hyper key"
  homepage "https://github.com/__TAP_REPO__"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on arch: :arm64
  depends_on macos: :__MACOS_NAME__

  app "__APP_NAME__.app"

  # First stops the installer of an update that waits for the app to quit, as it would replace the
  # app while Homebrew does. Quitting gives Caps Lock back.
  uninstall early_script: {
              executable:   "/usr/bin/pkill",
              args:         ["-f", "/Autoupdate __BUNDLE_ID__ "],
              must_succeed: false,
            },
            quit:         "__BUNDLE_ID__",
            login_item:   "__APP_NAME__"

  # Moved to the Trash as they are: a linked config loses its link, not the file it points at.
  zap trash: [
    "~/.config/hwyl",
    "~/Library/Application Support/__BUNDLE_ID__",
    "~/Library/Caches/__BUNDLE_ID__",
    "~/Library/HTTPStorages/__BUNDLE_ID__",
    "~/Library/HTTPStorages/__BUNDLE_ID__.binarycookies",
    "~/Library/Preferences/__BUNDLE_ID__.plist",
  ]

  caveats <<~EOS
    Open __APP_NAME__ to set it up. Its shortcuts need two permissions, and its
    Settings window asks for both:
      Accessibility, to move your windows
      Input Monitoring, to see Caps Lock
  EOS
end
