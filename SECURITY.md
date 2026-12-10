# Security policy

## Reporting a vulnerability

Please **don't open a public issue** for security problems. Report them privately
through GitHub: open the repository's **Security** tab and choose **Report a
vulnerability**. Include the steps to reproduce and the SleepGo version or commit.

We aim to acknowledge reports within a week.

## Supported versions

SleepGo is in early beta; only the latest version on the `main` branch receives fixes.

## What SleepGo does on your machine

So you can judge the impact of an issue:

- SleepGo runs local tools on your behalf: `go`, `gopls`, `dlv`, `git`, `gofmt`,
  `curl`, `docker`, `kubectl`, `sqlite3`/`psql`/`mysql`, and `claude` for AI Chat.
- The integrated terminal runs your login shell.
- A running SleepGo listens on a Unix socket in
  `~/Library/Application Support/SleepGo/` that only your user account can reach; later
  launches use it to hand over the files to open.
- SleepGo has no telemetry and no update check. It goes online only for actions you
  take: downloading a Go SDK or Go tools, HTTP Client requests, AI Chat, and remote
  images in a Markdown preview.
- AI Chat runs the Claude Code CLI in the mode you choose (edit files, plan or auto).
  In "edit files" and "auto" it can change files in your project.
