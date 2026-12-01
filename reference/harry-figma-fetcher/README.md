# Harry Figma Fetcher

The `harry-figma-fetcher` is a command-line tool used to fetch Figma documents
for the Harry application using the Figma import from DesignCompose. It also
validates that the fetched documents contain all the required nodes and
component variants needed by the application's UI model.

## Features

- **Fetch Figma Documents**: Downloads Figma documents and saves them in the
  serialized format used by DesignCompose.
- **ID Resolution**: Resolves document names to Figma file IDs using a mapping
  file (default: `scripts/figma-document-ids.json`).
- **Configuration Support**: Can read the Harry application configuration to
  determine which documents and root nodes are needed.
- **Validation**: Checks the downloaded document to ensure all required nodes
  and component variants defined in `UiModel` are present, emitting warnings or
  errors if they are missing.
- **Offline Mode**: Allows running the validation step on already downloaded
  documents without fetching them again.

## Usage

Run the tool using `cargo`:

```bash
cargo run --bin harry-figma-fetcher -- [OPTIONS]
```

### Examples

Here are some common commands for testing and usage:

**Fetch documents based on application config:**

```bash
cargo run -p harry-figma-fetcher -- -c service/harry-prebuilt/data/assets/sdv/config/cluster_display/harry-config.json
```

**Fetch a specific document by ID to a specific file:**

```bash
cargo run -p harry-figma-fetcher -- --doc-id <FIGMA_DOC_ID> --output /tmp/downloaded_doc.dcf
```

**Fetch using config and explicit API key:**

```bash
cargo run -p harry-figma-fetcher -- --config service/harry-prebuilt/data/assets/sdv/config/cluster_display/harry-config.json --api-key YOUR_ACCESS_KEY
```

**Fetch using config and custom IDs mapping file:**

```bash
cargo run -p harry-figma-fetcher -- --config service/harry-prebuilt/data/assets/sdv/config/cluster_display/harry-config.json --ids-json scripts/my-custom-ids.json
```

**Fetch using config and custom output directory:**

```bash
cargo run -p harry-figma-fetcher -- --config service/harry-prebuilt/data/assets/sdv/config/cluster_display/harry-config.json --output /tmp/figma_documents/
```

**Validate an existing document without downloading (Offline mode):**

```bash
cargo run -p harry-figma-fetcher -- --config service/harry-prebuilt/data/assets/sdv/config/cluster_display/harry-config.json --offline
```

### Testing

To run related tests:

```bash
cargo test -p harry-app --test document_test
```

## Arguments

| Short | Long         | Description                                                                                                                                                         |
| :---- | :----------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `-c`  | `--config`   | Path to the JSON configuration file (e.g., `harry-config.json`). If provided, the tool determines the document to fetch and the required root nodes from this file. |
| `-d`  | `--doc-id`   | The specific Figma document ID to fetch.                                                                                                                            |
| `-o`  | `--output`   | Folder or file path where the fetched document should be saved.                                                                                                     |
| `-i`  | `--ids-json` | Path to the JSON file containing the mapping of document names to IDs. Default: `scripts/figma-document-ids.json`.                                                  |
| `-k`  | `--api-key`  | Figma API Key (access token). If not provided, the tool will look for the `FIGMA_ACCESS_TOKEN` environment variable.                                                |
|       | `--offline`  | Run in offline mode. The tool will not download the document but will perform validation on the file at the target output path.                                     |

## Environment Variables

- `FIGMA_ACCESS_TOKEN`: Used as the Figma API key if the `--api-key` argument is
  not provided.

## Validation

After fetching (or in offline mode), the tool performs a validation check
against the `UiModel` metadata:

- It checks that all required nodes and components are present in the document.
- It validates that component variants match the expected sets defined in the
  model.

If any required node or variant is missing, the tool will log warnings or errors
to help developers identify issues in the Figma design file.
