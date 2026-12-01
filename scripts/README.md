# Figma Integration Scripts

This directory contains scripts and configurations for integrating Figma documents into the Display Safety project.

## How to manage and update Figma documents

The integration relies on logical names for Figma documents, rather than hardcoding raw Figma document hashes throughout the codebase. The `figma-document-ids.json` file serves as the single source of truth for mapping these logical names to the actual Figma document hashes.

### Adding or Updating a Figma Document

To test a new design locally or permanently update an existing document, follow these steps:

1. **Update `figma-document-ids.json`**:
   Open `scripts/figma-document-ids.json` and locate the document you want to update, or add a new entry. Replace the `doc_id` with the new hash from your Figma document URL.

   Example:
   ```json
   {
       "name": "cluster_main",
       "doc_id": "NEW_FIGMA_DOCUMENT_HASH_HERE"
   }
   ```

2. **Download the updated document**:
   Run the update script. This script reads the JSON file, downloads the necessary `.dcf` files from Figma, and places them in the correct directories using their logical names (e.g., `cluster_main.dcf`).

   ```bash
   ./scripts/update-cluster-from-figma.sh
   ```

3. **Verify changes**:
   Compile the code to ensure that everything is correct:
   ```bash
   m -j
   ```
   If testing locally on an emulator, restart `cvd`:
   ```bash
   cvd reset -y && launch_cvd --daemon
   ```

4. **Commit the changes**:
   If the design update is final, commit the modified `figma-document-ids.json` and the updated `.dcf` files downloaded by the script.

### Rationale

By abstracting raw Figma IDs behind logical names, we avoid having to globally search and replace document hashes across JSON configurations, bash scripts, Rust code, and Android.bp files every time a design changes. Configurations now point to stable, descriptive names like `cluster_main.dcf`.