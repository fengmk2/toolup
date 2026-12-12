# Starts the packaged terminal app in a pseudo-terminal, waits for its first screen, and stops it
# with SIGTERM, which the app takes as a request to quit. It fails when the screen does not show
# "Installed", the first tab, in time, or when the app does not exit with 0. The Homebrew
# formula's test does the same.
#
#   ruby .github/scripts/tui-first-screen.rb <executable> [seconds]
require "pty"
require "io/console"

exe = ARGV.fetch(0)
limit = Integer(ARGV.fetch(1, "60"))
output = +""
shown = false
status = nil

PTY.spawn({ "TERM" => "xterm-256color" }, exe) do |reader, _writer, pid|
  reader.winsize = [40, 120]
  deadline = Time.now + limit
  until (shown = output.include?("Installed")) || Time.now > deadline
    begin
      output << reader.read_nonblock(65_536)
    rescue IO::WaitReadable
      IO.select([reader], nil, nil, 0.5)
    rescue Errno::EIO, EOFError
      break
    end
  end
  begin
    Process.kill("TERM", pid)
  rescue Errno::ESRCH
    nil
  end
  # Read what the app writes as it quits: the terminal blocks a writer nobody reads.
  until (done = Process.wait2(pid, Process::WNOHANG)) || Time.now > deadline + 30
    begin
      output << reader.read_nonblock(65_536)
    rescue IO::WaitReadable
      IO.select([reader], nil, nil, 0.2)
    rescue Errno::EIO, EOFError
      sleep 0.2
    end
  end
  unless done
    Process.kill("KILL", pid)
    done = Process.wait2(pid)
  end
  status = done[1]
end

# The screen's text without the terminal's control sequences.
text = output.gsub(/\e\[[0-9;?<>=]*[ -\/]*[@-~]|\e[\]P_^][^\e\a]*(?:\a|\e\\)|\e[()][0-9A-B]|\e./, "")
puts text.split(/\r?\n/).map(&:rstrip).reject(&:empty?).first(20)
puts "#{output.bytesize} bytes, exit status #{status.exitstatus.inspect}#{" (signal #{status.termsig})" if status.signaled?}"
abort "The first screen did not show Installed within #{limit} seconds" unless shown
abort "The app did not exit with 0 after SIGTERM" unless status.exitstatus == 0
puts "The first screen showed Installed, and the app quit on SIGTERM"
