// SPDX-License-Identifier: MIT OR Apache-2.0
/**
 * Shared JSDoc type definitions. This module has no runtime code.
 * The shapes follow docs/api/README.md.
 */

/**
 * @typedef {Object} Session
 * @property {string} token Bearer JWT, as pasted by the user.
 * @property {string} baseUrl Origin prefix: "" for same origin, or "https://host".
 */

/**
 * @typedef {Object} Identity
 * @property {string} sub
 * @property {string} tenant_id
 */

/**
 * @typedef {Object} Violation
 * @property {string} path Such as "rules[2].category" or "name".
 * @property {string} message
 */

/**
 * @typedef {Object} Project
 * @property {string} id
 * @property {string} name
 */

/**
 * @typedef {Object} Model
 * @property {string} id
 * @property {string} project_id
 * @property {string} name
 * @property {string} neutral_model_key
 * @property {number} version
 */

/**
 * @typedef {Object} RuleRule
 * @property {string} target One of concrete, formwork, rebar, paint, flooring.
 * @property {string} category
 * @property {number} waste Ratio from 0 to 1.
 */

/**
 * @typedef {Object} RuleSetDocument
 * @property {string} name
 * @property {string} standard One of NRM2, CESMM4, MasterFormat, Custom.
 * @property {RuleRule[]} rules
 */

/**
 * A saved rule set. `id` is null when the server does not return one.
 * @typedef {Object} RuleRecord
 * @property {string|null} id
 * @property {number|string|null} updated_at
 * @property {RuleSetDocument} document
 */

/**
 * @typedef {Object} Takeoff
 * @property {string} id
 * @property {string} project_id
 * @property {string} model_id
 * @property {string} rule_set_id
 * @property {"pending"|"running"|"completed"|"failed"} status
 * @property {string|null} failure_reason
 * @property {number} created_at
 * @property {number|null} completed_at
 */

/**
 * @typedef {Object} Provenance
 * @property {string} measurement_id
 * @property {string} rule_id
 * @property {string|number} computed_at
 */

/**
 * @typedef {Object} Quantity
 * @property {string} id
 * @property {string} element_id
 * @property {string} classification
 * @property {number} quantity
 * @property {string} unit
 * @property {Provenance} [provenance]
 */

/**
 * @typedef {Object} Measurement
 * @property {string} id
 * @property {string} takeoff_id
 * @property {string} element_id
 * @property {string} classification
 * @property {number} value
 * @property {string} unit
 * @property {string} rule_id
 * @property {number} measured_at
 */

/**
 * @typedef {Object} TakeoffDetail
 * @property {Quantity[]} quantities
 * @property {Measurement[]} measurements
 */

/**
 * @typedef {Object} AuditEvent
 * @property {string} id
 * @property {string} takeoff_id
 * @property {string|null} quantity_id
 * @property {string} kind
 * @property {number|null} old_value
 * @property {number|null} new_value
 * @property {string} changed_by
 * @property {number} changed_at
 */

/**
 * @typedef {Object} CompareAdded
 * @property {string} element_id
 * @property {string} unit
 * @property {number} to
 */

/**
 * @typedef {Object} CompareRemoved
 * @property {string} element_id
 * @property {string} unit
 * @property {number} from
 */

/**
 * @typedef {Object} CompareChanged
 * @property {string} element_id
 * @property {string} unit
 * @property {number} from
 * @property {number} to
 */

/**
 * @typedef {Object} CompareResponse
 * @property {string} takeoff_id
 * @property {string} with
 * @property {CompareAdded[]} added
 * @property {CompareRemoved[]} removed
 * @property {CompareChanged[]} changed
 * @property {number} unchanged
 */

/**
 * @typedef {Object} ExportResult
 * @property {"csv"|"xlsx"} format
 * @property {string} key
 * @property {string} url
 * @property {number} expires_in
 */

export {};
