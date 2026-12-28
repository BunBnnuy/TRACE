//! Validación y normalización de entradas del catálogo.

use trace_evidence::has_sensitive_content;

use crate::error::CatalogError;
use crate::limits::{
    FIRST_PAGE, MAX_PAGE_SIZE, MAX_PROJECT_DESCRIPTION_CHARS, MAX_PROJECT_ENVIRONMENT_CHARS,
    MAX_PROJECT_NAME_CHARS, MAX_PROJECT_VERSION_CHARS, MAX_SEARCH_TEXT_CHARS,
};
use crate::model::{ProjectInput, ProjectSearch, ReferenceSearch};

pub(crate) struct NormalizedProject {
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) environment: String,
    pub(crate) version: String,
}

fn normalize_single_line(
    field: &'static str,
    value: &str,
    max_chars: usize,
) -> Result<String, CatalogError> {
    if value.contains('\n') || value.contains('\r') {
        return Err(CatalogError::InvalidProjectField {
            field,
            reason: "multiline",
        });
    }
    if value.chars().any(char::is_control) {
        return Err(CatalogError::InvalidProjectField {
            field,
            reason: "control_character",
        });
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(CatalogError::InvalidProjectField {
            field,
            reason: "empty",
        });
    }
    if trimmed.chars().count() > max_chars {
        return Err(CatalogError::InvalidProjectField {
            field,
            reason: "too_long",
        });
    }
    if has_sensitive_content(trimmed) {
        return Err(CatalogError::InvalidProjectField {
            field,
            reason: "sensitive_content",
        });
    }
    Ok(trimmed.to_owned())
}

pub(crate) fn normalize_project(input: ProjectInput) -> Result<NormalizedProject, CatalogError> {
    let name = normalize_single_line("name", &input.name, MAX_PROJECT_NAME_CHARS)?;
    let description = match input.description {
        None => None,
        Some(raw) => {
            if raw.contains('\n') || raw.contains('\r') || raw.chars().any(char::is_control) {
                return Err(CatalogError::InvalidProjectField {
                    field: "description",
                    reason: "control_character",
                });
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                if trimmed.chars().count() > MAX_PROJECT_DESCRIPTION_CHARS {
                    return Err(CatalogError::InvalidProjectField {
                        field: "description",
                        reason: "too_long",
                    });
                }
                if has_sensitive_content(trimmed) {
                    return Err(CatalogError::InvalidProjectField {
                        field: "description",
                        reason: "sensitive_content",
                    });
                }
                Some(trimmed.to_owned())
            }
        }
    };
    let environment = normalize_single_line(
        "environment",
        &input.environment,
        MAX_PROJECT_ENVIRONMENT_CHARS,
    )?;
    let version = normalize_single_line("version", &input.version, MAX_PROJECT_VERSION_CHARS)?;
    Ok(NormalizedProject {
        name,
        description,
        environment,
        version,
    })
}

fn normalize_search_text(
    field: &'static str,
    value: Option<String>,
) -> Result<Option<String>, CatalogError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    if raw.chars().any(char::is_control) {
        return Err(CatalogError::InvalidSearch {
            field,
            reason: "control_character",
        });
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_SEARCH_TEXT_CHARS {
        return Err(CatalogError::InvalidSearch {
            field,
            reason: "too_long",
        });
    }
    Ok(Some(trimmed.to_owned()))
}

pub(crate) fn page_offset(page: u32, page_size: u32) -> Result<i64, CatalogError> {
    if page < FIRST_PAGE {
        return Err(CatalogError::InvalidPage {
            field: "page",
            reason: "must_be_positive",
        });
    }
    if !(1..=MAX_PAGE_SIZE).contains(&page_size) {
        return Err(CatalogError::InvalidPage {
            field: "page_size",
            reason: "out_of_range",
        });
    }
    let offset = u64::from(page - 1)
        .checked_mul(u64::from(page_size))
        .ok_or(CatalogError::InvalidPage {
            field: "page",
            reason: "too_large",
        })?;
    i64::try_from(offset).map_err(|_| CatalogError::InvalidPage {
        field: "page",
        reason: "too_large",
    })
}

pub(crate) struct NormalizedProjectSearch {
    pub(crate) text: Option<String>,
    pub(crate) offset: i64,
}

pub(crate) fn normalize_project_search(
    search: &ProjectSearch,
) -> Result<NormalizedProjectSearch, CatalogError> {
    Ok(NormalizedProjectSearch {
        text: normalize_search_text("text", search.text.clone())?,
        offset: page_offset(search.page, search.page_size)?,
    })
}

pub(crate) struct NormalizedReferenceSearch {
    pub(crate) text: Option<String>,
    pub(crate) offset: i64,
}

pub(crate) fn normalize_reference_search(
    search: &ReferenceSearch,
) -> Result<NormalizedReferenceSearch, CatalogError> {
    Ok(NormalizedReferenceSearch {
        text: normalize_search_text("text", search.text.clone())?,
        offset: page_offset(search.page, search.page_size)?,
    })
}
