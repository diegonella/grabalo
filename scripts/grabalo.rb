cask "grabalo" do
  version "@VERSION@"
  sha256 "@SHA256@"

  url "https://github.com/diegonella/grabalo/releases/download/v#{version}/Grabalo-#{version}-macos-arm64.zip"
  name "Grabalo"
  desc "Native, lightweight screen recorder"
  homepage "https://github.com/diegonella/grabalo"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :sequoia

  app "Grabalo.app"

  zap trash: [
    "~/Library/Application Support/dev.grabalo.grabalo",
    "~/Library/Caches/dev.grabalo.app",
    "~/Library/Preferences/dev.grabalo.app.plist",
  ]
end
