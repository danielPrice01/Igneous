std = "luajit"
read_globals = { "vim" }
max_line_length = 120

-- Headless fixtures change editor options and stub Neovim functions.
files["tests"].globals = { "vim" }
