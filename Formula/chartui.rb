class Chartui < Formula
  desc "Live Binance USDT-M futures charts, indicators and alerts in the terminal"
  homepage "https://github.com/eerkan/chartui"
  url "https://github.com/eerkan/chartui/archive/f17eeba53cc9f98ab143db3d5acb31e8e0c120edcde5e4d9b90c310ae86e325a.tar.gz"
  version "0.15.0"
  sha256 "6318b2f639c7737ace8ed32610a35cad606a51e70ce64e556e39b4939c61a62b"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
  end

  test do
    assert_match "chartui #{version}", shell_output("#{bin}/chartui --version")
  end
end
