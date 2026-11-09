/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use har_platform_api::error::Error;

#[cfg(test)]
use mockall::automock;

/// File operations are abstracted into a separate module and instantiable struct
/// to enable mocking them in tests.
#[derive(Debug)]
#[allow(unused)]
pub struct FileOperations;

impl FileOperations {
    #[allow(unused)]
    pub fn new() -> Self {
        FileOperations {}
    }
}

#[cfg_attr(test, automock)]
#[allow(unused)]
impl FileOperations {
    pub fn read_as_bytes(&self, path: &String) -> Result<Vec<u8>, Error> {
        Ok(std::fs::read(path)?)
    }
    pub fn file_exists(&self, path: &String) -> Result<bool, Error> {
        let file_metadata = std::fs::metadata(path)?;
        Ok(file_metadata.is_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs::File;
    use std::io::Write;
    use uuid::Uuid;

    #[test]
    fn test_new_and_debug() {
        let ops = FileOperations::new();
        let _ = format!("{:?}", ops); // Cover Debug derive
    }

    #[test]
    fn test_read_as_bytes_success() {
        let ops = FileOperations::new();
        let mut temp_path = env::temp_dir();
        temp_path.push(format!("{}.test", Uuid::new_v4()));
        let path_str = temp_path.to_str().unwrap().to_string();

        let content = b"hello world";
        {
            let mut file = File::create(&temp_path).expect("failed to create temp file");
            file.write_all(content).expect("failed to write content");
        }

        let result = ops.read_as_bytes(&path_str);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), content);

        let _ = std::fs::remove_file(temp_path);
    }

    #[test]
    fn test_read_as_bytes_failure() {
        let ops = FileOperations::new();
        let mut temp_path = env::temp_dir();
        temp_path.push(format!("{}.nonexistent", Uuid::new_v4()));
        let path_str = temp_path.to_str().unwrap().to_string();

        let result = ops.read_as_bytes(&path_str);
        assert!(result.is_err());
    }

    #[test]
    fn test_file_exists_true() {
        let ops = FileOperations::new();
        let mut temp_path = env::temp_dir();
        temp_path.push(format!("{}.test", Uuid::new_v4()));
        let path_str = temp_path.to_str().unwrap().to_string();

        {
            File::create(&temp_path).expect("failed to create temp file");
        }

        let result = ops.file_exists(&path_str);
        assert!(result.is_ok());
        assert!(result.unwrap());

        let _ = std::fs::remove_file(temp_path);
    }

    #[test]
    fn test_file_exists_false_directory() {
        let ops = FileOperations::new();
        let temp_dir = env::temp_dir();
        let path_str = temp_dir.to_str().unwrap().to_string();

        let result = ops.file_exists(&path_str);
        assert!(result.is_ok());
        assert!(!result.unwrap()); // It is a directory, so is_file is false
    }

    #[test]
    fn test_file_exists_error_not_found() {
        let ops = FileOperations::new();
        let mut temp_path = env::temp_dir();
        temp_path.push(format!("{}.nonexistent", Uuid::new_v4()));
        let path_str = temp_path.to_str().unwrap().to_string();

        let result = ops.file_exists(&path_str);
        assert!(result.is_err());
    }
}
