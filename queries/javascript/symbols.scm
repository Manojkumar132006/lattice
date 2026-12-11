; Functions
(function_declaration
  name: (identifier) @fn.name
  body: (statement_block) @fn.body) @fn.item

; Methods inside classes
(method_definition
  name: (property_identifier) @fn.name
  body: (statement_block) @fn.body) @fn.item

; Classes
(class_declaration
  name: (identifier) @class.name) @class.item
