#!/usr/bin/env bash
set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Check for -f flag
FORCE=false
if [[ "$1" == "-f" ]]; then
    FORCE=true
fi

# Header
echo ""
if $FORCE; then
    echo -e "${RED}========================================${NC}"
    echo -e "${RED}  RELEASE MODE - CHANGES WILL BE PUSHED${NC}"
    echo -e "${RED}========================================${NC}"
else
    echo -e "${YELLOW}========================================${NC}"
    echo -e "${YELLOW}  DRY RUN MODE - No changes will be made${NC}"
    echo -e "${YELLOW}  Use -f to actually create and push tag${NC}"
    echo -e "${YELLOW}========================================${NC}"
fi
echo ""

# Extract version from Cargo.toml
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
if [[ -z "$VERSION" ]]; then
    echo -e "${RED}Error: Could not extract version from Cargo.toml${NC}"
    exit 1
fi

TAG="v$VERSION"
echo "Version from Cargo.toml: $VERSION"
echo "Tag to create: $TAG"
echo ""

# Check if tag already exists
if git rev-parse "$TAG" >/dev/null 2>&1; then
    echo -e "${RED}Error: Tag $TAG already exists!${NC}"
    echo "You probably forgot to update the version in Cargo.toml."
    exit 1
fi

echo -e "${GREEN}Tag $TAG does not exist yet - good${NC}"
echo ""

# Prompt for annotation message
DEFAULT_MSG="Release $TAG"
read -e -p "Tag message [$DEFAULT_MSG]: " -i "$DEFAULT_MSG" TAG_MSG
TAG_MSG="${TAG_MSG:-$DEFAULT_MSG}"
echo ""

if $FORCE; then
    echo "Creating annotated tag..."
    git tag -a "$TAG" -m "$TAG_MSG"
    echo -e "${GREEN}Tag $TAG created${NC}"
    echo ""

    echo "Pushing tag to origin..."
    # Using explicit tag push rather than --tags because:
    # - --tags pushes ALL local tags, including any accidental/test tags
    # - Explicit push is safer and more predictable for releases
    git push origin "$TAG"
    echo ""

    echo -e "${GREEN}========================================${NC}"
    echo -e "${GREEN}  Release $TAG pushed successfully!${NC}"
    echo -e "${GREEN}========================================${NC}"
else
    echo "Would create tag: $TAG"
    echo "With message: $TAG_MSG"
    echo ""
    echo -e "${YELLOW}========================================${NC}"
    echo -e "${YELLOW}  DRY RUN COMPLETE - Nothing was done${NC}"
    echo -e "${YELLOW}  Run with -f to create and push the tag${NC}"
    echo -e "${YELLOW}========================================${NC}"
fi
echo ""
