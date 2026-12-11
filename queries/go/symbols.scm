; Top-level functions
(function_declaration
  name: (identifier) @fn.name
  body: (block) @fn.body) @fn.item

; Methods
(method_declaration
  name: (field_identifier) @fn.name
  body: (block) @fn.body) @fn.item

; Struct / Interface / Type specs
(type_spec
  name: (type_identifier) @struct.name) @struct.item
