; Functions
(function_definition
  declarator: (function_declarator
    declarator: (identifier) @fn.name)
  body: (compound_statement) @fn.body) @fn.item

; Structs
(struct_specifier
  name: (type_identifier) @struct.name) @struct.item

; Enums
(enum_specifier
  name: (type_identifier) @enum.name) @enum.item
