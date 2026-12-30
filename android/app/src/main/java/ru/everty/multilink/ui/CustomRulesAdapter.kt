package ru.everty.multilink.ui

import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.TextView
import androidx.core.content.ContextCompat
import androidx.recyclerview.widget.RecyclerView
import ru.everty.multilink.R
import ru.everty.multilink.model.CustomRule

class CustomRulesAdapter(
    private var allRules: List<CustomRule>,
    private val onRuleClick: (CustomRule) -> Unit,
    private val onDeleteClick: (CustomRule) -> Unit,
    private val nodeName: (String) -> String? = { null }
) : RecyclerView.Adapter<CustomRulesAdapter.RuleViewHolder>() {

    private var filteredRules: List<CustomRule> = allRules
    private var currentFilterQuery: String = ""

    fun updateRules(newRules: List<CustomRule>) {
        allRules = newRules
        applyFilter()
    }

    fun filter(query: String) {
        currentFilterQuery = query.trim()
        applyFilter()
    }

    private fun applyFilter() {
        filteredRules = if (currentFilterQuery.isEmpty()) {
            allRules
        } else {
            allRules.filter { rule ->
                rule.pattern.contains(currentFilterQuery, ignoreCase = true) ||
                rule.action.contains(currentFilterQuery, ignoreCase = true) ||
                rule.type.contains(currentFilterQuery, ignoreCase = true)
            }
        }
        notifyDataSetChanged()
    }

    override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): RuleViewHolder {
        val view = LayoutInflater.from(parent.context).inflate(R.layout.item_custom_rule, parent, false)
        return RuleViewHolder(view)
    }

    override fun onBindViewHolder(holder: RuleViewHolder, position: Int) {
        holder.bind(filteredRules[position])
    }

    override fun getItemCount(): Int = filteredRules.size

    inner class RuleViewHolder(itemView: View) : RecyclerView.ViewHolder(itemView) {
        private val tvActionBadge: TextView = itemView.findViewById(R.id.tvRuleActionBadge)
        private val tvStatusBadge: TextView = itemView.findViewById(R.id.tvRuleStatusBadge)
        private val tvPattern: TextView = itemView.findViewById(R.id.tvRulePattern)
        private val tvType: TextView = itemView.findViewById(R.id.tvRuleType)
        private val btnDelete: ImageView = itemView.findViewById(R.id.btnDeleteRule)

        init {
            itemView.setOnClickListener {
                val pos = bindingAdapterPosition
                if (pos != RecyclerView.NO_POSITION) {
                    onRuleClick(filteredRules[pos])
                }
            }

            itemView.setOnFocusChangeListener { view, hasFocus ->
                val scale = if (hasFocus) 1.02f else 1.0f
                view.animate().scaleX(scale).scaleY(scale).setDuration(140).start()
            }

            btnDelete.setOnClickListener {
                val pos = bindingAdapterPosition
                if (pos != RecyclerView.NO_POSITION) {
                    onDeleteClick(filteredRules[pos])
                }
            }
        }

        fun bind(rule: CustomRule) {
            tvPattern.text = rule.pattern
            val selectedNode = rule.targetNodeId?.let(nodeName)
            tvType.text = if (selectedNode != null) "${rule.type} · $selectedNode" else rule.type
            tvActionBadge.text = rule.action

            if (rule.isEnabled) {
                itemView.alpha = 1.0f
                tvStatusBadge.visibility = View.GONE
                if (rule.action == "DIRECT") {
                    tvActionBadge.setTextColor(ContextCompat.getColor(itemView.context, R.color.accent_green))
                } else {
                    tvActionBadge.setTextColor(ContextCompat.getColor(itemView.context, R.color.accent_cyan))
                }
            } else {
                itemView.alpha = 0.55f
                tvStatusBadge.visibility = View.VISIBLE
                tvActionBadge.setTextColor(ContextCompat.getColor(itemView.context, R.color.text_muted))
            }
        }
    }
}
