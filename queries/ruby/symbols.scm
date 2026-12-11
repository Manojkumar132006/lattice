; Instance methods
(method
  name: (identifier) @fn.name
  body: (body_statement) @fn.body) @fn.item

; Singleton methods (def self.foo)
(singleton_method
  name: (identifier) @fn.name
  body: (body_statement) @fn.body) @fn.item

; Classes
(class
  name: (constant) @class.name) @class.item
