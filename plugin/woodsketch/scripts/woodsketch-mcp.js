#!/usr/bin/env node
// Starts the MCP server that comes with WoodSketch and hands it this process's own streams.
//
// This plugin carries no server of its own. WoodSketch is a 3D modeller -- a native program of
// about 40 MB -- and its MCP server is one command of the program's own command-line tool,
// installed with it. A plugin holds text files only, so what this file does is find that program
// where the installer put it and hand over to it. Nothing is downloaded, nothing is installed,
// and nothing runs that WoodSketch's own installer did not already put on the machine.
//
// Everything this looks at is written out below. In order: an explicit WOODSKETCH_CLI, the one
// path per platform that WoodSketch's installer uses, then the PATH.
//
// **Why JavaScript and not a shell script.** This used to be `woodsketch-mcp.sh`, started with
// `sh`. On Windows `sh` is Git Bash, which is not on every machine that runs Claude Code, so the
// plugin could simply fail to start there. Node is what Claude Code itself runs on, so it is
// always present. It is also the shape the plugin directory documents for starting a local
// server -- a file in the plugin run with plain arguments, rather than a shell.
//
// Nothing here writes to stdout: that is where JSON-RPC goes, and one stray line of English on
// it is a protocol error rather than a message anybody reads. Messages go to stderr.

"use strict";

const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

// Where WoodSketch's own installer puts the program. These are the paths the User Guide
// documents at <https://woodsketch.net/help>, under "Working with an assistant", and
// `apps/woodsketch/tests/plugin.rs` holds the two lists to each other.
function installedProgram() {
  if (process.platform === "darwin") {
    return "/Applications/WoodSketch.app/Contents/MacOS/woodsketch-cli";
  }
  if (process.platform === "win32") {
    // `current` is the folder the app keeps itself in and repoints when it updates, so this
    // path survives one. `path.join` is what turns it into a Windows path.
    const local = process.env.LOCALAPPDATA;
    return local ? path.join(local, "WoodSketch/current/woodsketch-cli.exe") : null;
  }
  return "/usr/bin/woodsketch-cli";
}

// A path worth starting: one that is there and is a file rather than a folder.
function isProgram(candidate) {
  try {
    return Boolean(candidate) && fs.statSync(candidate).isFile();
  } catch {
    return false;
  }
}

// 1. Told outright: a standalone copy, or a build somebody is working on.
// 2. Where WoodSketch's own installer puts it.
// 3. Failing both, the bare name, which leaves the PATH search to the operating system -- and
//    an ENOENT below if it isn't there either.
const found = [process.env.WOODSKETCH_CLI, installedProgram()].find(isProgram);
const program = found || (process.platform === "win32" ? "woodsketch-cli.exe" : "woodsketch-cli");

// `inherit` gives the server this process's own stdin, stdout and stderr, so JSON-RPC passes
// between Claude and the server untouched: nothing here reads it, buffers it or writes to it.
const server = spawn(program, ["mcp"], { stdio: "inherit" });

server.on("error", (error) => {
  if (error.code === "ENOENT") {
    console.error("WoodSketch's command-line program (woodsketch-cli) was not found.");
    console.error("Install WoodSketch from https://woodsketch.net, or set WOODSKETCH_CLI to the path of the program.");
  } else {
    console.error("WoodSketch's command-line program could not be started: " + error.message);
  }
  process.exit(1);
});

// The server's own exit is this launcher's exit: it is standing in for the program, not running
// it. A signal has no exit code of its own, so it is reported as a plain failure.
server.on("exit", (code, signal) => {
  process.exit(signal ? 1 : code === null ? 0 : code);
});
