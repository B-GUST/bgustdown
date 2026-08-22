#!/usr/bin/env bash
# ==============================================================================
# bgustdown Skill Installer
# Installs the bgustdown CLI, the bgustdown-mcp server (Model Context Protocol)
# and the agent skill manifest into the local agent skill directories.
# ==============================================================================

set -e

GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m'

echo -e "${BLUE}=== bgustdown Agent Skill Installer ===${NC}"

# Step 1: Detect runtime dependencies
echo -e "\n${BLUE}[1/5] Checking runtime dependencies...${NC}"

if ! command -v node &> /dev/null; then
    echo -e "${RED}Error: Node.js is not installed. Please install Node.js (v18+).${NC}"
    exit 1
fi
echo -e "  - Node.js: ${GREEN}$(node -v)${NC} (Found)"

if ! command -v npm &> /dev/null; then
    echo -e "${RED}Error: npm is not installed.${NC}"
    exit 1
fi
echo -e "  - npm: ${GREEN}$(npm -v)${NC} (Found)"

# Step 2: Install the CLI globally
echo -e "\n${BLUE}[2/5] Installing bgustdown CLI globally...${NC}"
npm install -g bgustdown

# Step 3: Install the MCP server globally
echo -e "\n${BLUE}[3/5] Installing bgustdown-mcp server globally...${NC}"
npm install -g bgustdown-mcp

# Step 4: Install the agent skill manifest
echo -e "\n${BLUE}[4/5] Installing agent skill manifest...${NC}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" &> /dev/null && pwd)"
SKILL_SOURCE="$SCRIPT_DIR/SKILL.md"

install_skill_dir() {
    local target="$1"
    if [ -d "$target" ]; then
        mkdir -p "$target/bgustdown"
        cp "$SKILL_SOURCE" "$target/bgustdown/SKILL.md"
        echo -e "  - ${GREEN}$target/bgustdown/SKILL.md${NC} (Installed)"
    fi
}

install_skill_dir "$HOME/.claude/skills"
install_skill_dir "$HOME/.opencode/skills"

# Step 5: Print MCP configuration snippet
echo -e "\n${BLUE}[5/5] Configuration snippet (add to your MCP client):${NC}"
cat <<'EOF'
{
  "mcpServers": {
    "bgustdown": {
      "command": "npx",
      "args": ["bgustdown-mcp"]
    }
  }
}
EOF

echo -e "\n${GREEN}=== Installation Complete ===${NC}"
echo -e "CLI:      ${BLUE}bgustdown convert <file>${NC}"
echo -e "MCP:      ${BLUE}npx bgustdown-mcp${NC}"
echo -e "OCR:      optional, via the independent service ${BLUE}bgustreadimg${NC} (npm install -g bgustreadimg)"